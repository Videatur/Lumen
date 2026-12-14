//! Installed games, found by name (see [`crate::games`]).

use super::Provider;
use crate::games::{self, GameEntry, GameIndex, LIST_SCORE};
use crate::matcher::Query;
use crate::{Action, ItemKind, SearchItem};

/// Games matched by name or alias; a keyword alone (`giochi`, `games`)
/// lists them all, by name. Empty until the platform layer has found them.
#[derive(Debug, Clone)]
pub struct GamesProvider {
    index: GameIndex,
}

impl GamesProvider {
    /// A provider searching `index`.
    pub fn new(index: GameIndex) -> Self {
        Self { index }
    }
}

/// The result row of a game.
fn item(game: GameEntry, score: u32) -> SearchItem {
    SearchItem {
        id: format!("game:{}", game.id),
        title: game.name,
        subtitle: game.launcher.display_name().to_owned(),
        kind: ItemKind::Game,
        action: Action::LaunchGame {
            launch: game.launch,
            icon: game.icon,
        },
        secondary_action: game.install_dir.map(Action::RevealPath),
        score,
    }
}

impl Provider for GamesProvider {
    fn name(&self) -> &'static str {
        "games"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let mut found = self.index.search(query);
        if games::is_list_keyword(query.text) {
            // Every game, by name (stable sort: the index order), below
            // the games actually named like the keyword.
            let named: Vec<String> = found.iter().map(|(g, _)| g.id.clone()).collect();
            found.extend(
                self.index
                    .all()
                    .into_iter()
                    .filter(|g| !named.contains(&g.id))
                    .map(|g| (g, LIST_SCORE)),
            );
        }
        out.extend(found.into_iter().map(|(game, score)| item(game, score)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::tests::game;
    use crate::games::{GameLaunch, Launcher};
    use crate::i18n::{Lang, scoped};

    fn index() -> GameIndex {
        let index = GameIndex::default();
        let mut rdr2 = game(Launcher::Rockstar, "rdr2", "Red Dead Redemption 2");
        rdr2.install_dir = Some(r"D:\Rockstar Games\Red Dead Redemption 2".into());
        rdr2.icon = Some(r"D:\Rockstar Games\Red Dead Redemption 2\RDR2.exe".into());
        index.replace(vec![
            game(Launcher::Steam, "230410", "Warframe"),
            rdr2,
            game(Launcher::Steam, "1903340", "Clair Obscur: Expedition 33"),
        ]);
        index
    }

    fn search(raw: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        GamesProvider::new(index()).search(&Query::parse(raw).unwrap(), &mut out);
        out
    }

    #[test]
    fn items_start_the_game() {
        let found = search("red dead");
        assert_eq!(found.len(), 1);
        let rdr2 = &found[0];
        assert_eq!(rdr2.id, "game:rockstar:rdr2");
        assert_eq!(rdr2.subtitle, "Rockstar Games");
        assert_eq!(rdr2.kind, ItemKind::Game);
        assert_eq!(
            rdr2.action,
            Action::LaunchGame {
                launch: GameLaunch::open(r"D:\Games\rdr2.exe"),
                icon: Some(r"D:\Rockstar Games\Red Dead Redemption 2\RDR2.exe".into()),
            }
        );
        assert_eq!(
            rdr2.secondary_action,
            Some(Action::RevealPath(
                r"D:\Rockstar Games\Red Dead Redemption 2".into()
            ))
        );
        assert_eq!(
            rdr2.icon_source().as_deref(),
            Some(r"D:\Rockstar Games\Red Dead Redemption 2\RDR2.exe")
        );
        assert_eq!(search("expedition")[0].subtitle, "Steam");
    }

    #[test]
    fn a_keyword_lists_every_game_by_name() {
        let _it = scoped(Lang::It);
        for keyword in ["giochi", "Gioco", "games"] {
            let titles: Vec<_> = search(keyword).into_iter().map(|i| i.title).collect();
            assert_eq!(
                titles,
                [
                    "Clair Obscur: Expedition 33",
                    "Red Dead Redemption 2",
                    "Warframe"
                ],
                "{keyword}"
            );
        }
        assert!(search("giochi rossi").is_empty());
    }
}
