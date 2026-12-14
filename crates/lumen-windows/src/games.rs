//! Installed games, read from the records of the game launchers:
//!
//! | Launcher        | Where                                                                  |
//! |-----------------|------------------------------------------------------------------------|
//! | Steam           | `SteamPath` → `libraryfolders.vdf` → `appmanifest_*.acf`; `Uninstall\Steam App <id>` for the localized name and icon |
//! | Epic Games      | `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item`          |
//! | GOG             | `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\<id>`                         |
//! | Ubisoft Connect | `HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\<id>`             |
//! | EA app          | `<game folder>\__Installer\installerdata.xml`; folders from `HKLM\SOFTWARE\…\EA Games\<game>` (`Install Dir`), `Uninstall` keys of the EA installer and `%ProgramFiles%\EA Games` |
//! | Battle.net      | `%ProgramData%\Battle.net\Agent\product.db`                            |
//! | Riot            | `Uninstall\Riot Game <product>.<patchline>`                            |
//! | Rockstar Games  | `HKLM\SOFTWARE\WOW6432Node\Rockstar Games\<game>` + its `Uninstall` key |
//! | Xbox            | `<fixed drive>:\XboxGames\*\Content\MicrosoftGame.config`              |
//!
//! Each launcher is read on its own: one that fails is logged and skipped.
//! The EA app's own list of games is encrypted with a key made from the
//! hardware: its games are found by their folders instead (see [`ea`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use lumen_core::games::{
    GameEntry, GameLaunch, Launcher, battlenet, ea, epic, icon_path, riot, steam, xbox,
};
use lumen_core::platform::GameCatalog;
use lumen_core::{Error, Result};
use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::{PACKAGE_ID, PackageFamilyNameFromId};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey,
    RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::secure::owned_by_trusted;
use crate::volumes::is_local_path;

/// Finds the games of every supported launcher.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsGameCatalog;

type Finder = fn(&Uninstall) -> Result<Vec<GameEntry>>;

impl GameCatalog for WindowsGameCatalog {
    fn discover(&self) -> Result<Vec<GameEntry>> {
        let started = Instant::now();
        let uninstall = Uninstall::read();
        let finders: [(Launcher, Finder); 9] = [
            (Launcher::Steam, |u| Ok(find_steam(u))),
            (Launcher::Epic, |u| Ok(find_epic(u))),
            (Launcher::Gog, |u| Ok(find_gog(u))),
            (Launcher::Ubisoft, |u| Ok(find_ubisoft(u))),
            (Launcher::Ea, |u| Ok(find_ea(u))),
            (Launcher::BattleNet, find_battlenet),
            (Launcher::Riot, |u| Ok(find_riot(u))),
            (Launcher::Rockstar, |u| Ok(find_rockstar(u))),
            (Launcher::Xbox, |u| Ok(find_xbox(u))),
        ];
        let mut found = Vec::new();
        for (launcher, find) in finders {
            match find(&uninstall) {
                Ok(games) => {
                    if !games.is_empty() {
                        log::info!("{} games: {}", launcher.display_name(), games.len());
                    }
                    found.extend(games);
                }
                Err(err) => log::warn!("{} games not read: {err}", launcher.display_name()),
            }
        }
        log::debug!("games found in {:.0?}", started.elapsed());
        Ok(found)
    }
}

// ---------------------------------------------------------------- registry

/// An open registry key, closed on drop.
struct Key(HKEY);

impl Key {
    fn open(root: HKEY, path: &str) -> Option<Self> {
        let mut key = HKEY::default();
        // SAFETY: the path is a NUL-terminated wide string and `key` is
        // writable.
        let status =
            unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &raw mut key) };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }

    fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut buffer = [0u16; 256];
        for index in 0.. {
            #[allow(clippy::cast_possible_truncation, reason = "a fixed small buffer")]
            let mut len = buffer.len() as u32;
            // SAFETY: `buffer` is writable for `len` characters.
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &raw mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status == ERROR_SUCCESS {
                let len = (len as usize).min(buffer.len());
                names.push(String::from_utf16_lossy(&buffer[..len]));
            } else if index > 10_000 {
                break;
            }
        }
        names
    }

    /// A text value of the key, or of its `subkey`; `None` if missing or
    /// empty.
    fn string(&self, subkey: Option<&str>, value: &str) -> Option<String> {
        let subkey = subkey.map(HSTRING::from);
        let subkey = subkey
            .as_ref()
            .map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
        let value = HSTRING::from(value);
        let mut size = 0u32;
        // SAFETY: asks for the size only; the strings outlive the call.
        let status = unsafe {
            RegGetValueW(
                self.0,
                subkey,
                &value,
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&raw mut size),
            )
        };
        if status != ERROR_SUCCESS || !(4..=64 * 1024).contains(&size) {
            return None;
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        // SAFETY: `buffer` is writable for `size` bytes.
        let status = unsafe {
            RegGetValueW(
                self.0,
                subkey,
                &value,
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&raw mut size),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        let text = String::from_utf16_lossy(&buffer[..len]).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key was opened by `RegOpenKeyExW` and is closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// A text value of `root\path`.
fn reg_string(root: HKEY, path: &str, value: &str) -> Option<String> {
    Key::open(root, path)?.string(None, value)
}

/// An `Uninstall` key: what Programs and Features lists.
#[derive(Debug, Default)]
struct UninstallEntry {
    key: String,
    display_name: Option<String>,
    display_icon: Option<String>,
    install_location: Option<String>,
    uninstall_string: Option<String>,
}

/// The `Uninstall` keys of the machine (64- and 32-bit) and of the user.
struct Uninstall(Vec<UninstallEntry>);

impl Uninstall {
    const PATH: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    const PATH_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

    fn read() -> Self {
        let mut entries = Vec::new();
        for (root, path) in [
            (HKEY_LOCAL_MACHINE, Self::PATH),
            (HKEY_LOCAL_MACHINE, Self::PATH_32),
            (HKEY_CURRENT_USER, Self::PATH),
        ] {
            let Some(parent) = Key::open(root, path) else {
                continue;
            };
            for key in parent.subkeys() {
                let value = |name: &str| parent.string(Some(&key), name);
                entries.push(UninstallEntry {
                    display_name: value("DisplayName"),
                    display_icon: value("DisplayIcon"),
                    install_location: value("InstallLocation"),
                    uninstall_string: value("UninstallString"),
                    key,
                });
            }
        }
        Self(entries)
    }

    /// The first key named `name` (any case) that has a display name.
    fn by_key(&self, name: &str) -> Option<&UninstallEntry> {
        self.0
            .iter()
            .find(|e| e.key.eq_ignore_ascii_case(name) && e.display_name.is_some())
    }

    /// The key whose `InstallLocation` is `dir`.
    fn by_location(&self, dir: &Path) -> Option<&UninstallEntry> {
        self.0.iter().find(|e| {
            e.install_location
                .as_deref()
                .is_some_and(|l| same_path(Path::new(l), dir))
        })
    }
}

// ---------------------------------------------------------------- helpers

/// The same folder but for case, slashes and a trailing separator.
fn same_path(a: &Path, b: &Path) -> bool {
    let key = |p: &Path| {
        p.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    key(a) == key(b)
}

/// `path` as a string if it is an existing file on a local drive.
fn existing_file(path: &Path) -> Option<String> {
    (is_local_path(path) && path.is_file()).then(|| path.to_string_lossy().into_owned())
}

/// Whether `path` is an existing folder on a local drive. The launchers'
/// records name folders that are checked with this before anything else:
/// see [`is_local_path`].
fn local_dir(path: &Path) -> bool {
    is_local_path(path) && path.is_dir()
}

/// The text of a launcher's record, unless another ordinary user owns it
/// (see [`owned_by_trusted`]): such a file could name any program as a
/// game, under any name.
fn read_record(path: &Path) -> Option<String> {
    trusted_record(path)?;
    std::fs::read_to_string(path).ok()
}

/// `Some` if `path` exists and its owner may be trusted; logs a file left out.
fn trusted_record(path: &Path) -> Option<()> {
    if !path.is_file() {
        return None;
    }
    if owned_by_trusted(path) {
        Some(())
    } else {
        log::warn!(
            "game record ignored, owned by another user: {}",
            path.display()
        );
        None
    }
}

/// The icon of an `Uninstall` key's `DisplayIcon`, if the file exists.
fn display_icon(entry: Option<&UninstallEntry>) -> Option<String> {
    let icon = icon_path(entry?.display_icon.as_deref()?)?;
    existing_file(&icon)
}

/// `%name%` as a path.
fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// The files of `dir` with this extension.
fn files_with_extension(dir: &Path, extension: &str) -> Vec<PathBuf> {
    if !is_local_path(dir) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(extension))
        })
        .collect();
    files.sort();
    files
}

// ------------------------------------------------------------------ Steam

/// Steam's folder: `SteamPath` of the user (`c:/program files (x86)/steam`),
/// else `InstallPath` of the machine.
fn steam_root() -> Option<PathBuf> {
    reg_string(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath")
        .or_else(|| {
            reg_string(
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\WOW6432Node\Valve\Steam",
                "InstallPath",
            )
        })
        .or_else(|| reg_string(HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"))
        .map(|p| steam::normalize_path(&p))
        .filter(|p| local_dir(p))
}

fn find_steam(uninstall: &Uninstall) -> Vec<GameEntry> {
    let Some(root) = steam_root() else {
        return Vec::new();
    };
    let steam_exe = existing_file(&root.join("steam.exe"));
    // The folders as `libraryfolders.vdf` spells them (`SteamPath` is
    // lower case), and Steam's own folder even if it is not listed.
    let mut libraries: Vec<PathBuf> = Vec::new();
    if let Some(text) = read_record(&root.join(r"steamapps\libraryfolders.vdf")) {
        for library in steam::library_folders(&text) {
            if local_dir(&library) && !libraries.iter().any(|l| same_path(l, &library)) {
                libraries.push(library);
            }
        }
    }
    if !libraries.iter().any(|l| same_path(l, &root)) {
        libraries.insert(0, root.clone());
    }
    let mut seen = HashSet::new();
    let mut games = Vec::new();
    for library in &libraries {
        for manifest in files_with_extension(&library.join("steamapps"), "acf") {
            let is_manifest = manifest
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().starts_with("appmanifest_"));
            if !is_manifest {
                continue;
            }
            let Some(app) = read_record(&manifest).and_then(|text| steam::app_manifest(&text))
            else {
                continue;
            };
            if !seen.insert(app.app_id) {
                continue;
            }
            let key = uninstall.by_key(&format!("Steam App {}", app.app_id));
            let localized = key
                .and_then(|k| k.display_name.clone())
                .filter(|n| *n != app.name);
            let (name, aliases) = match localized {
                Some(localized) => (localized, vec![app.name.clone()]),
                None => (app.name.clone(), Vec::new()),
            };
            games.push(GameEntry {
                id: format!("steam:{}", app.app_id),
                name,
                aliases,
                launcher: Launcher::Steam,
                launch: GameLaunch::open(steam::launch_uri(app.app_id)),
                icon: display_icon(key).or_else(|| steam_exe.clone()),
                install_dir: Some(steam::install_path(library, &app)),
                app_id: None,
            });
        }
    }
    games
}

// ------------------------------------------------------------------- Epic

fn find_epic(_: &Uninstall) -> Vec<GameEntry> {
    let Some(dir) = env_path("ProgramData")
        .map(|d| d.join(r"Epic\EpicGamesLauncher\Data\Manifests"))
        .filter(|d| local_dir(d))
    else {
        return Vec::new();
    };
    let mut games = Vec::new();
    for manifest in files_with_extension(&dir, "item") {
        let Some(game) = read_record(&manifest).and_then(|json| epic::parse_manifest(&json)) else {
            continue;
        };
        if !local_dir(&game.install_location) {
            continue;
        }
        let icon = game
            .launch_executable
            .as_deref()
            .and_then(|exe| existing_file(&game.install_location.join(exe.replace('/', "\\"))));
        games.push(GameEntry {
            id: format!("epic:{}", game.app_name),
            name: game.name,
            aliases: Vec::new(),
            launcher: Launcher::Epic,
            launch: GameLaunch::open(game.launch_uri),
            icon,
            install_dir: Some(game.install_location),
            app_id: None,
        });
    }
    games
}

// -------------------------------------------------------------------- GOG

/// GOG Galaxy's key, with the client's folder and executable.
const GALAXY: &str = r"SOFTWARE\WOW6432Node\GOG.com\GalaxyClient";

fn find_gog(_: &Uninstall) -> Vec<GameEntry> {
    let Some(parent) = Key::open(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\GOG.com\Games") else {
        return Vec::new();
    };
    let galaxy =
        reg_string(HKEY_LOCAL_MACHINE, &format!(r"{GALAXY}\paths"), "client").and_then(|dir| {
            let exe = reg_string(HKEY_LOCAL_MACHINE, GALAXY, "clientExecutable")
                .unwrap_or_else(|| "GalaxyClient.exe".to_owned());
            let path = PathBuf::from(&dir).join(exe);
            existing_file(&path).map(|exe| (exe, PathBuf::from(dir)))
        });
    let mut games = Vec::new();
    for id in parent.subkeys() {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let value = |name: &str| parent.string(Some(&id), name);
        let (Some(name), Some(path)) = (value("gameName"), value("path")) else {
            continue;
        };
        let path = PathBuf::from(path);
        if !local_dir(&path) || path.to_string_lossy().contains('"') {
            continue;
        }
        let exe = value("exe").and_then(|e| existing_file(Path::new(&e)));
        let launch = match (&galaxy, &exe) {
            (Some((client, dir)), _) => GameLaunch {
                target: client.clone(),
                args: Some(format!(
                    "/command=runGame /gameId={id} /path=\"{}\"",
                    path.display()
                )),
                dir: Some(dir.clone()),
            },
            (None, Some(exe)) => GameLaunch {
                target: exe.clone(),
                args: None,
                dir: Some(path.clone()),
            },
            (None, None) => continue,
        };
        games.push(GameEntry {
            id: format!("gog:{id}"),
            name,
            aliases: Vec::new(),
            launcher: Launcher::Gog,
            launch,
            icon: exe,
            install_dir: Some(path),
            app_id: None,
        });
    }
    games
}

// ---------------------------------------------------------------- Ubisoft

fn find_ubisoft(uninstall: &Uninstall) -> Vec<GameEntry> {
    let Some(parent) = Key::open(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs",
    ) else {
        return Vec::new();
    };
    let mut games = Vec::new();
    for id in parent.subkeys() {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Some(dir) = parent
            .string(Some(&id), "InstallDir")
            .map(|d| PathBuf::from(d.replace('/', "\\")))
            .filter(|d| local_dir(d))
        else {
            continue;
        };
        let key = uninstall.by_key(&format!("Uplay Install {id}"));
        let name = key
            .and_then(|k| k.display_name.clone())
            .or_else(|| {
                dir.components()
                    .next_back()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| id.clone());
        games.push(GameEntry {
            id: format!("ubisoft:{id}"),
            name,
            aliases: Vec::new(),
            launcher: Launcher::Ubisoft,
            launch: GameLaunch::open(format!("uplay://launch/{id}/0")),
            icon: display_icon(key),
            install_dir: Some(dir),
            app_id: None,
        });
    }
    games
}

// --------------------------------------------------------------------- EA

/// Keys (under `HKLM`) whose subkeys are EA games with an `Install Dir`.
const EA_GAME_KEYS: [&str; 4] = [
    r"SOFTWARE\WOW6432Node\EA Games",
    r"SOFTWARE\EA Games",
    r"SOFTWARE\WOW6432Node\Electronic Arts",
    r"SOFTWARE\Electronic Arts",
];

/// The folders where the EA app (or Origin) may have installed a game: the
/// `Install Dir` of the EA keys, the `InstallLocation` of the `Uninstall`
/// keys whose uninstaller is the EA installer's `Cleanup.exe`, and the
/// folders of `%ProgramFiles%\EA Games`. Only those with an
/// `__Installer\installerdata.xml` are games.
fn ea_folders(uninstall: &Uninstall) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for path in EA_GAME_KEYS {
        let Some(parent) = Key::open(HKEY_LOCAL_MACHINE, path) else {
            continue;
        };
        for subkey in parent.subkeys() {
            if let Some(dir) = parent.string(Some(&subkey), "Install Dir") {
                folders.push(PathBuf::from(dir.replace('/', "\\")));
            }
        }
    }
    for entry in &uninstall.0 {
        let by_ea_installer = entry
            .uninstall_string
            .as_deref()
            .and_then(riot::program_of_command)
            .is_some_and(|program| program.to_lowercase().contains(r"\eainstaller\"));
        if by_ea_installer && let Some(dir) = &entry.install_location {
            folders.push(PathBuf::from(dir.replace('/', "\\")));
        }
    }
    if let Some(root) = env_path("ProgramFiles").map(|p| p.join("EA Games"))
        && local_dir(&root)
        && let Ok(entries) = std::fs::read_dir(&root)
    {
        let mut found: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        found.sort();
        folders.extend(found);
    }
    let mut unique: Vec<PathBuf> = Vec::new();
    for folder in folders {
        if !unique.iter().any(|u| same_path(u, &folder)) && local_dir(&folder) {
            unique.push(folder);
        }
    }
    unique
}

fn find_ea(uninstall: &Uninstall) -> Vec<GameEntry> {
    let lang = lumen_core::i18n::lang().code();
    let mut games = Vec::new();
    let mut seen = HashSet::new();
    for dir in ea_folders(uninstall) {
        let Some(manifest) = read_record(&dir.join(r"__Installer\installerdata.xml"))
            .and_then(|xml| ea::parse_installer_data(&xml, lang))
        else {
            continue;
        };
        if !seen.insert(manifest.content_ids[0].clone()) {
            continue;
        }
        let icon = manifest
            .executable
            .as_ref()
            .and_then(|exe| existing_file(&dir.join(exe)))
            .or_else(|| display_icon(uninstall.by_location(&dir)));
        games.push(GameEntry {
            id: format!("ea:{}", manifest.content_ids[0]),
            launch: GameLaunch::open(manifest.launch_uri()),
            name: manifest.name,
            aliases: manifest.english_name.into_iter().collect(),
            launcher: Launcher::Ea,
            icon,
            install_dir: Some(dir),
            app_id: None,
        });
    }
    games
}

// ------------------------------------------------------------- Battle.net

/// `Battle.net.exe`, which starts the games.
fn battlenet_client(uninstall: &Uninstall) -> Option<String> {
    let installed = uninstall
        .by_key("Battle.net")
        .and_then(|k| k.install_location.as_deref())
        .map(PathBuf::from);
    let default = env_path("ProgramFiles(x86)").map(|p| p.join("Battle.net"));
    [installed, default]
        .into_iter()
        .flatten()
        .find_map(|dir| existing_file(&dir.join("Battle.net.exe")))
}

/// `exe` in `dir` or in one of its folders (`_retail_\Wow.exe`).
fn find_exe(dir: &Path, exe: &str) -> Option<String> {
    existing_file(&dir.join(exe)).or_else(|| {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        folders.sort();
        folders.iter().find_map(|f| existing_file(&f.join(exe)))
    })
}

fn find_battlenet(uninstall: &Uninstall) -> Result<Vec<GameEntry>> {
    let Some(db) = env_path("ProgramData").map(|d| d.join(r"Battle.net\Agent\product.db")) else {
        return Ok(Vec::new());
    };
    if trusted_record(&db).is_none() {
        return Ok(Vec::new());
    }
    let bytes = match std::fs::read(&db) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(Error::Platform(format!("{}: {err}", db.display()))),
    };
    let client = battlenet_client(uninstall)
        .ok_or_else(|| Error::Platform("Battle.net.exe not found".into()))?;
    let mut games = Vec::new();
    for install in battlenet::parse_product_db(&bytes) {
        if !battlenet::is_game(&install) || install.install_path.is_empty() {
            continue;
        }
        let dir = PathBuf::from(install.install_path.replace('/', "\\"));
        if !local_dir(&dir) {
            continue;
        }
        let product = battlenet::known_product(&install.product_code);
        let launch = GameLaunch {
            target: client.clone(),
            args: product.map(|p| battlenet::launch_args(p.launch)),
            dir: None,
        };
        let icon = product
            .and_then(|p| find_exe(&dir, p.exe))
            .or_else(|| Some(client.clone()));
        games.push(GameEntry {
            id: format!("battlenet:{}", install.uid),
            name: product.map_or_else(|| install.uid.clone(), |p| p.name.to_owned()),
            aliases: Vec::new(),
            launcher: Launcher::BattleNet,
            launch,
            icon,
            install_dir: Some(dir),
            app_id: None,
        });
    }
    Ok(games)
}

// ------------------------------------------------------------------- Riot

/// `RiotClientServices.exe`: the default client of
/// `RiotClientInstalls.json`, else the program of an uninstall command.
fn riot_client(entry: &UninstallEntry) -> Option<String> {
    // The uninstall command first: it is in the registry, which only the
    // user (HKCU) or the administrators (HKLM) can change, while anyone may
    // create the JSON file in `%ProgramData%\Riot Games`.
    let from_command = entry
        .uninstall_string
        .as_deref()
        .and_then(riot::program_of_command)
        .map(str::to_owned);
    let from_json = env_path("ProgramData")
        .map(|d| d.join(r"Riot Games\RiotClientInstalls.json"))
        .and_then(|p| read_record(&p))
        .and_then(|json| riot::default_client(&json));
    [from_command, from_json]
        .into_iter()
        .flatten()
        .map(|p| PathBuf::from(p.replace('/', "\\")))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
        .find_map(|p| existing_file(&p))
}

fn find_riot(uninstall: &Uninstall) -> Vec<GameEntry> {
    let mut games = Vec::new();
    for entry in &uninstall.0 {
        let Some(product) = riot::parse_key_name(&entry.key) else {
            continue;
        };
        let Some(client) = riot_client(entry) else {
            log::info!("Riot Client not found for {}", entry.key);
            continue;
        };
        let name = entry
            .display_name
            .clone()
            .unwrap_or_else(|| product.product.clone());
        games.push(GameEntry {
            id: format!("riot:{}.{}", product.product, product.patchline),
            name,
            aliases: Vec::new(),
            launcher: Launcher::Riot,
            launch: GameLaunch {
                target: client,
                args: Some(riot::launch_args(&product)),
                dir: None,
            },
            icon: display_icon(Some(entry)),
            install_dir: entry
                .install_location
                .as_deref()
                .map(|l| PathBuf::from(l.replace('/', "\\")))
                .filter(|d| local_dir(d)),
            app_id: None,
        });
    }
    games
}

// --------------------------------------------------------------- Rockstar

/// Rockstar's own programs, registered beside the games.
fn is_rockstar_tool(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["launcher", "social club", "sdk"]
        .iter()
        .any(|t| lower.contains(t))
}

fn find_rockstar(uninstall: &Uninstall) -> Vec<GameEntry> {
    let Some(parent) = Key::open(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Rockstar Games") else {
        return Vec::new();
    };
    let mut games = Vec::new();
    for subkey in parent.subkeys() {
        if is_rockstar_tool(&subkey) {
            continue;
        }
        let Some(dir) = parent
            .string(Some(&subkey), "InstallFolder")
            .map(PathBuf::from)
            .filter(|d| local_dir(d))
        else {
            continue;
        };
        let entry = uninstall.by_location(&dir);
        let name = entry
            .and_then(|e| e.display_name.clone())
            .unwrap_or_else(|| subkey.clone());
        if is_rockstar_tool(&name) {
            continue;
        }
        let Some(exe) = display_icon(entry).filter(|p| {
            Path::new(p)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        }) else {
            log::info!("Rockstar game {subkey}: no executable");
            continue;
        };
        games.push(GameEntry {
            id: format!("rockstar:{subkey}"),
            name,
            aliases: Vec::new(),
            launcher: Launcher::Rockstar,
            launch: GameLaunch {
                target: exe.clone(),
                args: None,
                dir: Some(dir.clone()),
            },
            icon: Some(exe),
            install_dir: Some(dir),
            app_id: None,
        });
    }
    games
}

// ------------------------------------------------------------------- Xbox

/// The package family name of a package name and publisher
/// (`Name_ksqcvrsvwz2jp`).
fn package_family_name(name: &str, publisher: &str) -> Option<String> {
    let mut name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut publisher: Vec<u16> = publisher.encode_utf16().chain([0]).collect();
    let id = PACKAGE_ID {
        name: PWSTR(name.as_mut_ptr()),
        publisher: PWSTR(publisher.as_mut_ptr()),
        ..Default::default()
    };
    let mut buffer = [0u16; 256];
    #[allow(clippy::cast_possible_truncation, reason = "a fixed small buffer")]
    let mut len = buffer.len() as u32;
    // SAFETY: `id` points to NUL-terminated strings that outlive the call,
    // and `buffer` is writable for `len` characters.
    let status = unsafe {
        PackageFamilyNameFromId(
            &raw const id,
            &raw mut len,
            Some(PWSTR(buffer.as_mut_ptr())),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let family = String::from_utf16_lossy(&buffer[..end]);
    (!family.is_empty()).then_some(family)
}

fn find_xbox(_: &Uninstall) -> Vec<GameEntry> {
    let mut games = Vec::new();
    for drive in crate::volumes::fixed_drives() {
        let Ok(folders) = std::fs::read_dir(Path::new(&drive.root()).join("XboxGames")) else {
            continue;
        };
        let mut folders: Vec<PathBuf> = folders.flatten().map(|e| e.path()).collect();
        folders.sort();
        for folder in folders {
            let content = folder.join("Content");
            let Some(config) = std::fs::read_to_string(content.join("MicrosoftGame.config"))
                .ok()
                .and_then(|xml| xbox::parse_config(&xml))
            else {
                continue;
            };
            let Some(family) = package_family_name(&config.identity_name, &config.publisher) else {
                log::info!("Xbox game {}: no package family name", folder.display());
                continue;
            };
            let app_id = xbox::apps_folder_id(&family, &config.executable_id);
            let target = format!(r"shell:AppsFolder\{app_id}");
            let name = config.display_name.clone().unwrap_or_else(|| {
                folder
                    .file_name()
                    .map_or_else(|| family.clone(), |n| n.to_string_lossy().into_owned())
            });
            games.push(GameEntry {
                id: format!("xbox:{family}"),
                name,
                aliases: Vec::new(),
                launcher: Launcher::Xbox,
                launch: GameLaunch::open(target.clone()),
                icon: Some(target),
                install_dir: Some(content),
                app_id: Some(app_id),
            });
        }
    }
    games
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::games::LaunchTarget;

    /// Prints every game of this PC:
    /// `cargo test -p lumen-windows games -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads this PC's launchers"]
    fn discover_this_pc() {
        let started = Instant::now();
        let mut found = WindowsGameCatalog.discover().unwrap();
        let elapsed = started.elapsed();
        found.sort_by_key(|g| {
            (
                g.launcher.display_name(),
                lumen_core::games::plain_name(&g.name),
            )
        });
        for game in &found {
            let icon_exists = game
                .icon
                .as_deref()
                .is_some_and(|i| i.starts_with("shell:") || Path::new(i).is_file());
            println!(
                "{:<15} {:<42} {} {}\n    id={} target={} args={:?} dir={:?}\n    icon={:?} (exists: {icon_exists}) install={:?} aliases={:?}",
                game.launcher.display_name(),
                game.name,
                if LaunchTarget::classify(&game.launch.target).is_some() {
                    "launchable"
                } else {
                    "REFUSED"
                },
                game.app_id.as_deref().unwrap_or(""),
                game.id,
                game.launch.target,
                game.launch.args,
                game.launch.dir,
                game.icon,
                game.install_dir,
                game.aliases,
            );
        }
        println!("{} games in {elapsed:.0?}", found.len());
        assert!(
            found
                .iter()
                .all(|g| LaunchTarget::classify(&g.launch.target).is_some())
        );
    }

    #[test]
    fn paths_compare_loosely() {
        assert!(same_path(
            Path::new("C:/Riot Games/League of Legends/"),
            Path::new(r"c:\riot games\league of legends")
        ));
        assert!(!same_path(Path::new(r"C:\a"), Path::new(r"C:\ab")));
        assert!(is_rockstar_tool("Rockstar Games Social Club"));
        assert!(is_rockstar_tool("Launcher"));
        assert!(!is_rockstar_tool("Red Dead Redemption 2"));
    }

    #[test]
    fn family_names() {
        assert_eq!(
            package_family_name(
                "Xbox360BackwardCompatibil.PrimaryConkerLiveReloade",
                "CN=92ADE8CC-2A9A-4DF3-9BAF-18AF498CAA12"
            )
            .as_deref(),
            Some("Xbox360BackwardCompatibil.PrimaryConkerLiveReloade_ksqcvrsvwz2jp")
        );
        assert_eq!(
            package_family_name(
                "Microsoft.WindowsCalculator",
                "CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"
            )
            .as_deref(),
            Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe")
        );
    }
}
