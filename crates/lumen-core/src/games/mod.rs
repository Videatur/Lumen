//! Installed games, found through the launchers that installed them
//! (Steam, Epic Games, GOG, Ubisoft Connect, EA app, Battle.net, Riot,
//! Rockstar Games, Xbox), like Raycast's games.
//!
//! The platform layer ([`crate::platform::GameCatalog`]) reads each
//! launcher's own records with the pure parsers of this module
//! ([`vdf`], [`steam`], [`epic`], [`ea`], [`battlenet`], [`riot`], [`xbox`]); the
//! [`GameIndex`] is searched on every keystroke, and hides from the
//! applications the shortcuts of the games it lists ([`GameIndex::hides`]).

pub mod battlenet;
pub mod ea;
pub mod epic;
pub mod riot;
pub mod steam;
mod text;
pub mod vdf;
pub mod xbox;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

pub use text::{GamesText, keyword_texts, of, text};

use crate::matcher::{self, Query};
use crate::platform::AppEntry;

/// The program a game was installed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Launcher {
    Steam,
    Epic,
    Gog,
    Ubisoft,
    Ea,
    BattleNet,
    Riot,
    Rockstar,
    Xbox,
}

impl Launcher {
    /// Its name, as its maker writes it.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Epic => "Epic Games",
            Self::Gog => "GOG",
            Self::Ubisoft => "Ubisoft Connect",
            Self::Ea => "EA app",
            Self::BattleNet => "Battle.net",
            Self::Riot => "Riot",
            Self::Rockstar => "Rockstar Games",
            Self::Xbox => "Xbox",
        }
    }

    /// Prefix of [`GameEntry::id`] (`steam:1888930`).
    pub const fn id_prefix(self) -> &'static str {
        match self {
            Self::Steam => "steam",
            Self::Epic => "epic",
            Self::Gog => "gog",
            Self::Ubisoft => "ubisoft",
            Self::Ea => "ea",
            Self::BattleNet => "battlenet",
            Self::Riot => "riot",
            Self::Rockstar => "rockstar",
            Self::Xbox => "xbox",
        }
    }
}

/// How a game starts: the shell opens `target` with `args` in `dir`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GameLaunch {
    /// An executable path, a `shell:AppsFolder\…` id or a launcher URI
    /// (`steam://rungameid/1888930`); see [`LaunchTarget::classify`].
    pub target: String,
    pub args: Option<String>,
    /// Working directory of an executable.
    pub dir: Option<PathBuf>,
}

impl GameLaunch {
    /// Opens `target` as it is.
    pub fn open(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            args: None,
            dir: None,
        }
    }
}

/// An installed game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameEntry {
    /// Stable id: launcher and the launcher's own id (`steam:1888930`).
    pub id: String,
    /// The name shown ("The Last of Us™ Parte I").
    pub name: String,
    /// Other names it is found by (the English name of a localized one).
    pub aliases: Vec<String>,
    pub launcher: Launcher,
    pub launch: GameLaunch,
    /// Shell parsing name of its icon: an `.ico` or `.exe` path, or a
    /// `shell:AppsFolder\…` id.
    pub icon: Option<String>,
    pub install_dir: Option<PathBuf>,
    /// Its id in `shell:AppsFolder`, when it has one (packaged games): the
    /// application with this id is the same game.
    pub app_id: Option<String>,
}

/// What a [`GameLaunch::target`] is. Anything else is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchTarget {
    /// An absolute local `.exe` path (whether it exists is for the caller
    /// to check).
    Executable(PathBuf),
    /// `shell:AppsFolder\<AUMID>`.
    AppsFolder,
    /// A URI of one of the [`LAUNCHER_SCHEMES`].
    Uri,
}

/// URI schemes of the game launchers, the only ones a game may open.
pub const LAUNCHER_SCHEMES: [&str; 6] = [
    "steam",
    "com.epicgames.launcher",
    "uplay",
    "goggalaxy",
    "battlenet",
    // The EA app (it kept Origin's scheme).
    "origin2",
];

impl LaunchTarget {
    /// What `target` is, if it is something a game may start.
    pub fn classify(target: &str) -> Option<Self> {
        if target.is_empty() || target.contains(['\0', '\n', '\r']) {
            return None;
        }
        if let Some(id) = strip_prefix_ignore_case(target, r"shell:AppsFolder\") {
            let valid = !id.is_empty()
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-!{}".contains(&b));
            return valid.then_some(Self::AppsFolder);
        }
        if let Some((scheme, rest)) = target.split_once(':')
            && scheme.len() > 1
            && !rest.starts_with('\\')
        {
            return LAUNCHER_SCHEMES
                .iter()
                .any(|s| s.eq_ignore_ascii_case(scheme))
                .then_some(Self::Uri);
        }
        let path = Path::new(target);
        let local = target.len() > 3
            && target.as_bytes()[0].is_ascii_alphabetic()
            && target[1..].starts_with(":\\")
            && !crate::util::is_remote_path(target)
            && !target.contains("\\..\\")
            // `game.txt:stream.exe`: an alternate data stream.
            && !target[2..].contains(':');
        let exe = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        (local && exe).then(|| Self::Executable(path.to_owned()))
    }
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// The name without trademark signs and with single spaces: what is
/// matched ("The Last of Us™ Part I" → "The Last of Us Part I").
pub fn plain_name(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '™' | '®' | '©'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lower-case letters and digits only: names that differ in punctuation
/// and signs ("Dune: Awakening", "Dune Awakening") compare equal.
pub fn normalized_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `"D:\Games\RDR2.exe"` or `C:\…\Battle.net.exe,0` (an icon resource) as
/// a path, with forward slashes turned into backslashes.
pub fn icon_path(display_icon: &str) -> Option<PathBuf> {
    let text = display_icon.trim();
    let text = match text.strip_prefix('"') {
        Some(quoted) => &quoted[..quoted.find('"')?],
        None => text
            .rsplit_once(',')
            .filter(|(_, index)| {
                index
                    .trim()
                    .trim_start_matches('-')
                    .bytes()
                    .all(|b| b.is_ascii_digit())
            })
            .map_or(text, |(path, _)| path),
    };
    let text = text.trim();
    (!text.is_empty()).then(|| PathBuf::from(text.replace('/', "\\")))
}

/// A game prepared for matching.
#[derive(Debug)]
struct Prepared {
    entry: GameEntry,
    /// The lower-case plain name, then the aliases'.
    names: Vec<String>,
}

/// What hides an application that is a listed game.
#[derive(Debug, Default)]
struct Hidden {
    /// Lower-case `shell:AppsFolder` ids.
    app_ids: HashSet<String>,
    steam_ids: HashSet<u32>,
    /// [`normalized_name`]s of the names and aliases.
    names: HashSet<String>,
    /// Lower-case install folders, ending in `\`.
    dirs: Vec<String>,
}

#[derive(Debug, Default)]
struct Snapshot {
    games: Vec<Prepared>,
    hidden: Hidden,
}

/// Shared, swappable list of installed games, filled in the background by
/// the platform layer; empty until then and while the category is off.
#[derive(Debug, Clone, Default)]
pub struct GameIndex(Arc<RwLock<Arc<Snapshot>>>);

/// Score of every game when a keyword lists them all: below a name match.
pub const LIST_SCORE: u32 = 100;

impl GameIndex {
    /// Replaces the games, sorted by name and without repeated ids.
    pub fn replace(&self, mut games: Vec<GameEntry>) {
        games.sort_by_cached_key(|g| (plain_name(&g.name).to_lowercase(), g.id.clone()));
        let mut seen = HashSet::new();
        games.retain(|g| seen.insert(g.id.clone()));
        let mut hidden = Hidden::default();
        let prepared = games
            .into_iter()
            .map(|entry| {
                if let Some(id) = &entry.app_id {
                    hidden.app_ids.insert(id.to_lowercase());
                }
                if entry.launcher == Launcher::Steam
                    && let Some(id) = steam::app_id_of_uri(&entry.launch.target)
                {
                    hidden.steam_ids.insert(id);
                }
                if let Some(dir) = &entry.install_dir {
                    hidden.dirs.push(folder_key(dir));
                }
                let names: Vec<String> = std::iter::once(&entry.name)
                    .chain(&entry.aliases)
                    .map(|n| plain_name(n).to_lowercase())
                    .collect();
                for name in &names {
                    let normalized = normalized_name(name);
                    if !normalized.is_empty() {
                        hidden.names.insert(normalized);
                    }
                }
                Prepared { entry, names }
            })
            .collect();
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(Snapshot {
            games: prepared,
            hidden,
        });
    }

    fn snapshot(&self) -> Arc<Snapshot> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Number of games.
    pub fn len(&self) -> usize {
        self.snapshot().games.len()
    }

    /// No game was found (yet), or the category is off.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every game, by name.
    pub fn all(&self) -> Vec<GameEntry> {
        self.snapshot()
            .games
            .iter()
            .map(|p| p.entry.clone())
            .collect()
    }

    /// The game with this [`GameEntry::id`].
    pub fn get(&self, id: &str) -> Option<GameEntry> {
        self.snapshot()
            .games
            .iter()
            .find(|p| p.entry.id == id)
            .map(|p| p.entry.clone())
    }

    /// Games whose name or an alias matches `query`, with their score.
    pub fn search(&self, query: &Query<'_>) -> Vec<(GameEntry, u32)> {
        // Trademark signs typed (rarely) are ignored like those of names.
        let plain = plain_name(query.text);
        let Some(query) = Query::parse(&plain) else {
            return Vec::new();
        };
        self.snapshot()
            .games
            .iter()
            .filter_map(|p| {
                let score = p
                    .names
                    .iter()
                    .filter_map(|n| matcher::score_lower(&query, n))
                    .max()?;
                Some((p.entry.clone(), score))
            })
            .collect()
    }

    /// Whether `app` is one of the games, so the applications leave it
    /// out: the same `shell:AppsFolder` id, Steam's shortcut of the game
    /// (`steam://rungameid/<id>`), a program in a game's folder, or the
    /// same name but for case, punctuation and trademark signs.
    pub fn hides(&self, app: &AppEntry) -> bool {
        let snapshot = self.snapshot();
        let hidden = &snapshot.hidden;
        if snapshot.games.is_empty() {
            return false;
        }
        if hidden.app_ids.contains(&app.launch_id.to_lowercase()) {
            return true;
        }
        if steam::app_id_of_uri(&app.launch_id).is_some_and(|id| hidden.steam_ids.contains(&id)) {
            return true;
        }
        if let Some(path) = &app.path {
            let path = folder_key(path);
            if hidden.dirs.iter().any(|dir| path.starts_with(dir.as_str())) {
                return true;
            }
        }
        let name = normalized_name(&app.name);
        !name.is_empty() && hidden.names.contains(&name)
    }
}

/// Lower case, backslashes, ending in `\`: compares folders by prefix.
fn folder_key(path: &Path) -> String {
    let mut key = path.to_string_lossy().replace('/', "\\").to_lowercase();
    if !key.ends_with('\\') {
        key.push('\\');
    }
    key
}

/// `raw` is one of the words that list every game (`giochi`, `games`).
pub fn is_list_keyword(raw: &str) -> bool {
    let lower = raw.trim().to_lowercase();
    !lower.is_empty() && keyword_texts().any(|t| t.keywords.contains(&lower.as_str()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn game(launcher: Launcher, id: &str, name: &str) -> GameEntry {
        GameEntry {
            id: format!("{}:{id}", launcher.id_prefix()),
            name: name.to_owned(),
            aliases: Vec::new(),
            launcher,
            launch: GameLaunch::open(if launcher == Launcher::Steam {
                steam::launch_uri(id.parse().unwrap())
            } else {
                format!(r"D:\Games\{id}.exe")
            }),
            icon: None,
            install_dir: None,
            app_id: None,
        }
    }

    fn app(name: &str, launch_id: &str, path: Option<&str>) -> AppEntry {
        AppEntry {
            name: name.to_owned(),
            launch_id: launch_id.to_owned(),
            path: path.map(PathBuf::from),
        }
    }

    fn names(index: &GameIndex, query: &str) -> Vec<String> {
        let mut found = index.search(&Query::parse(query).unwrap());
        found.sort_by_key(|(_, s)| std::cmp::Reverse(*s));
        found.into_iter().map(|(g, _)| g.name).collect()
    }

    #[test]
    fn search_by_name_and_alias_ignoring_trademarks() {
        let index = GameIndex::default();
        let mut tlou = game(Launcher::Steam, "1888930", "The Last of Us™ Parte I");
        tlou.aliases.push("The Last of Us™ Part I".into());
        index.replace(vec![
            tlou,
            game(Launcher::Steam, "230410", "Warframe"),
            game(Launcher::Rockstar, "rdr2", "Red Dead Redemption 2"),
            game(Launcher::Steam, "230410", "Warframe (again)"),
        ]);
        assert_eq!(index.len(), 3);
        assert_eq!(
            names(&index, "last of us part"),
            ["The Last of Us™ Parte I"]
        );
        assert_eq!(names(&index, "us™ part i"), ["The Last of Us™ Parte I"]);
        assert_eq!(names(&index, "rdr"), ["Red Dead Redemption 2"]);
        assert_eq!(names(&index, "warf"), ["Warframe"]);
        assert!(names(&index, "zzz").is_empty());
        let all: Vec<_> = index.all().into_iter().map(|g| g.name).collect();
        assert_eq!(
            all,
            [
                "Red Dead Redemption 2",
                "The Last of Us™ Parte I",
                "Warframe"
            ]
        );
        assert_eq!(index.get("steam:230410").unwrap().name, "Warframe");
    }

    #[test]
    fn hides_the_applications_that_are_games() {
        let index = GameIndex::default();
        assert!(!index.hides(&app("Dune Awakening", "x", None)));
        let mut conker = game(Launcher::Xbox, "conker", "Conker: Live and Reloaded");
        conker.app_id = Some("Xbox360.Conker_ksqcvrsvwz2jp!App".into());
        let mut rdr2 = game(Launcher::Rockstar, "rdr2", "Red Dead Redemption 2");
        rdr2.install_dir = Some(r"D:/Rockstar Games/Red Dead Redemption 2".into());
        index.replace(vec![
            game(Launcher::Steam, "1172710", "Dune: Awakening"),
            game(Launcher::Steam, "1888930", "The Last of Us™ Part I"),
            conker,
            rdr2,
            game(Launcher::Riot, "lol", "League of Legends"),
        ]);
        // Steam's Start menu shortcut, by its link.
        assert!(index.hides(&app("Whatever", "steam://rungameid/1888930", None)));
        assert!(!index.hides(&app("Other", "steam://rungameid/1", None)));
        // The same name but for punctuation.
        assert!(index.hides(&app("Dune Awakening", "a", None)));
        assert!(index.hides(&app(
            "League of Legends",
            "Microsoft.AutoGenerated.{7288}",
            None
        )));
        // The same packaged app.
        assert!(index.hides(&app("Conker", "XBOX360.Conker_ksqcvrsvwz2jp!App", None)));
        // A program in the game's folder.
        assert!(index.hides(&app(
            "RDR2 Tool",
            "b",
            Some(r"d:\rockstar games\red dead redemption 2\tools\x.exe")
        )));
        assert!(!index.hides(&app(
            "Something",
            "c",
            Some(r"D:\Rockstar Games\Red Dead Redemption 2 Mods\x.exe")
        )));
        assert!(!index.hides(&app("Steam", "steam-id", Some(r"C:\Steam\steam.exe"))));
        index.replace(Vec::new());
        assert!(!index.hides(&app("Dune Awakening", "a", None)));
    }

    #[test]
    fn launch_targets() {
        use LaunchTarget as T;
        assert_eq!(T::classify("steam://rungameid/1"), Some(T::Uri));
        assert_eq!(
            T::classify("com.epicgames.launcher://apps/a%3Ab%3Ac?action=launch&silent=true"),
            Some(T::Uri)
        );
        assert_eq!(T::classify("uplay://launch/5/0"), Some(T::Uri));
        assert_eq!(T::classify("GOGGALAXY://openGameView/1"), Some(T::Uri));
        assert_eq!(T::classify("battlenet://WoW"), Some(T::Uri));
        assert_eq!(
            T::classify("origin2://game/launch?offerIds=1010268"),
            Some(T::Uri)
        );
        assert_eq!(
            T::classify(r"shell:AppsFolder\Pkg_abc!App"),
            Some(T::AppsFolder)
        );
        assert_eq!(
            T::classify(r"D:\Rockstar Games\RDR2.EXE"),
            Some(T::Executable(PathBuf::from(r"D:\Rockstar Games\RDR2.EXE")))
        );
        for refused in [
            "",
            "https://example.com",
            "file:///C:/x.exe",
            "ms-settings:",
            "javascript:alert(1)",
            r"\\server\share\game.exe",
            r"//server/share/game.exe",
            r"D:\Games\setup.bat",
            r"Games\game.exe",
            r"D:\Games\..\x.exe",
            r"D:\Games\readme.txt:hidden.exe",
            r"shell:AppsFolder\..\x",
            r"shell:Startup",
            "steam://run\n1",
        ] {
            assert_eq!(T::classify(refused), None, "{refused}");
        }
    }

    #[test]
    fn names_and_icons() {
        assert_eq!(
            plain_name(" The Last of Us™  Part I "),
            "The Last of Us Part I"
        );
        assert_eq!(normalized_name("Dune: Awakening®"), "duneawakening");
        assert_eq!(
            icon_path(r#""D:\Rockstar Games\Red Dead Redemption 2\RDR2.exe""#),
            Some(PathBuf::from(
                r"D:\Rockstar Games\Red Dead Redemption 2\RDR2.exe"
            ))
        );
        assert_eq!(
            icon_path(r"C:\Program Files (x86)\Battle.net\Battle.net.exe,0"),
            Some(PathBuf::from(
                r"C:\Program Files (x86)\Battle.net\Battle.net.exe"
            ))
        );
        assert_eq!(
            icon_path("C:/ProgramData/Riot Games/Metadata/lol.live/lol.live.ico"),
            Some(PathBuf::from(
                r"C:\ProgramData\Riot Games\Metadata\lol.live\lol.live.ico"
            ))
        );
        assert_eq!(icon_path(""), None);
        assert_eq!(icon_path("\"\""), None);
    }

    #[test]
    fn list_keywords() {
        let _it = crate::i18n::scoped(crate::i18n::Lang::It);
        assert!(is_list_keyword("giochi"));
        assert!(is_list_keyword(" Giochi "));
        assert!(is_list_keyword("games"));
        assert!(is_list_keyword("game"));
        assert!(!is_list_keyword("spiele"));
        assert!(!is_list_keyword("giochi steam"));
        assert!(!is_list_keyword(""));
    }
}
