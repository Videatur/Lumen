//! Built-in system commands and `Lumen`'s own entries.

use super::Provider;
use crate::matcher::{self, Query};
use crate::{Action, ItemKind, SearchItem, SystemCommand, i18n};

/// Built-in system commands (lock, sleep, shutdown, ...), found by their
/// name and keywords in the active language and in English.
#[derive(Debug, Clone, Copy)]
pub struct CommandsProvider {
    /// System commands too, not only `Lumen`'s own entries.
    system: bool,
}

impl Default for CommandsProvider {
    fn default() -> Self {
        Self { system: true }
    }
}

impl CommandsProvider {
    /// With `system` off, only `Lumen`'s own commands are found (its
    /// settings, quit, window position): the category is switched off.
    pub const fn new(system: bool) -> Self {
        Self { system }
    }
}

impl Provider for CommandsProvider {
    fn name(&self) -> &'static str {
        "commands"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let m = i18n::t();
        for command in SystemCommand::ALL {
            if !self.system && !command.is_lumen_own() {
                continue;
            }
            let candidates = i18n::keyword_languages().flat_map(|messages| {
                let text = command.text(messages);
                std::iter::once(text.title).chain(text.keywords.iter().copied())
            });
            let Some(score) = matcher::best_score(query, candidates) else {
                continue;
            };
            out.push(SearchItem {
                id: format!("cmd:{}", command.id()),
                title: command.title().to_owned(),
                subtitle: if command == SystemCommand::LumenSettings {
                    m.settings.subtitle.to_owned()
                } else if command.requires_confirmation() {
                    m.system_command_confirm.to_owned()
                } else {
                    m.system_command.to_owned()
                },
                kind: ItemKind::Command,
                action: Action::System(command),
                secondary_action: None,
                score,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn search(text: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        CommandsProvider::default().search(&Query::parse(text).unwrap(), &mut out);
        out
    }

    #[test]
    fn switched_off_keeps_lumen_settings() {
        let _it = scoped(Lang::It);
        let mut out = Vec::new();
        let off = CommandsProvider::new(false);
        off.search(&Query::parse("spegni").unwrap(), &mut out);
        assert!(out.is_empty(), "{out:?}");
        off.search(&Query::parse("impostazioni lumen").unwrap(), &mut out);
        assert!(
            out.iter()
                .any(|i| i.action == Action::System(SystemCommand::LumenSettings)),
            "{out:?}"
        );
    }

    #[test]
    fn finds_by_italian_and_english() {
        let _it = scoped(Lang::It);
        assert!(
            search("spegni")
                .iter()
                .any(|i| i.action == Action::System(SystemCommand::Shutdown))
        );
        assert!(
            search("lock")
                .iter()
                .any(|i| i.action == Action::System(SystemCommand::Lock))
        );
        assert!(
            search("cestino")
                .iter()
                .any(|i| i.action == Action::System(SystemCommand::EmptyRecycleBin))
        );
    }

    #[test]
    fn finds_by_other_languages() {
        let _de = scoped(Lang::De);
        let found = search("herunterfahren");
        assert_eq!(found[0].title, "Herunterfahren");
        assert!(
            search("shutdown")
                .iter()
                .any(|i| i.title == "Herunterfahren")
        );
        // Only the active language and English.
        assert!(search("spegni").is_empty());
        let _el = scoped(Lang::El);
        assert!(
            search("Επανεκκίνηση")
                .iter()
                .any(|i| i.action == Action::System(SystemCommand::Restart))
        );
    }

    /// "Impostazioni" finds both the Windows settings and `Lumen`'s own,
    /// in the active language and in English.
    #[test]
    fn settings_finds_windows_and_lumen_settings() {
        let _it = scoped(Lang::It);
        for text in ["impostazioni", "settings"] {
            let found = search(text);
            for wanted in [SystemCommand::OpenSettings, SystemCommand::LumenSettings] {
                assert!(
                    found.iter().any(|i| i.action == Action::System(wanted)),
                    "{text}: {wanted:?}"
                );
            }
        }
        let own = search("impostazioni lumen");
        assert_eq!(own[0].title, "Impostazioni di Lumen");
        assert_eq!(own[0].subtitle, i18n::t().settings.subtitle);
        let _de = scoped(Lang::De);
        assert!(
            search("einstellungen")
                .iter()
                .any(|i| i.title == "Lumen-Einstellungen")
        );
    }

    #[test]
    fn finds_reset_window_position() {
        let reset = Action::System(SystemCommand::ResetWindowPosition);
        let _it = scoped(Lang::It);
        for text in ["posizione finestra", "ripristina posizione", "reset window"] {
            assert!(search(text).iter().any(|i| i.action == reset), "{text}");
        }
        assert_eq!(
            search("ripristina posizione finestra")[0].title,
            "Ripristina posizione finestra"
        );
        let _fr = scoped(Lang::Fr);
        assert!(
            search("position de la fenêtre")
                .iter()
                .any(|i| i.action == reset)
        );
    }

    #[test]
    fn finds_pick_color() {
        let pick = Action::System(SystemCommand::PickColor);
        let _it = scoped(Lang::It);
        for text in [
            "scegli colore",
            "colore",
            "contagocce",
            "pick color",
            "color picker",
        ] {
            assert!(search(text).iter().any(|i| i.action == pick), "{text}");
        }
        assert_eq!(search("scegli colore")[0].title, "Scegli colore");
        // A Lumen tool: found with the system commands switched off too.
        let mut out = Vec::new();
        CommandsProvider::new(false).search(&Query::parse("colore").unwrap(), &mut out);
        assert!(out.iter().any(|i| i.action == pick), "{out:?}");
        let _en = scoped(Lang::En);
        assert_eq!(search("pick color")[0].title, "Pick Color");
    }

    #[test]
    fn indices_match_all() {
        for (i, command) in SystemCommand::ALL.iter().enumerate() {
            assert_eq!(command.index(), i);
        }
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = SystemCommand::ALL.iter().map(|c| c.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SystemCommand::ALL.len());
    }
}
