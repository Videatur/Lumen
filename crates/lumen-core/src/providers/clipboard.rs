//! The commands of the clipboard history: show it, clear it.

use super::Provider;
use crate::clipboard;
use crate::item::ClipboardCommand;
use crate::matcher::{self, Query};
use crate::{Action, ItemKind, SearchItem};

/// "Clipboard history" and "Clear clipboard history", found by their
/// name and keywords in the active language and in English. The entries
/// themselves are only listed in the history's own view, never among
/// the other results.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClipboardProvider;

impl Provider for ClipboardProvider {
    fn name(&self) -> &'static str {
        "clipboard"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let text = clipboard::text();
        let entries = [
            (ClipboardCommand::Open, &text.open, text.open_subtitle),
            (ClipboardCommand::Clear, &text.clear, text.clear_subtitle),
        ];
        for (command, shown, subtitle) in entries {
            let candidates = clipboard::keyword_texts().flat_map(|t| {
                let words = match command {
                    ClipboardCommand::Clear => &t.clear,
                    _ => &t.open,
                };
                std::iter::once(words.title).chain(words.keywords.iter().copied())
            });
            let Some(score) = matcher::best_score(query, candidates) else {
                continue;
            };
            out.push(SearchItem {
                id: format!("clipboard:{}", command.id()),
                title: shown.title.to_owned(),
                subtitle: subtitle.to_owned(),
                kind: ItemKind::Command,
                action: Action::Clipboard(command),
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

    fn found(text: &str) -> Vec<Action> {
        let mut out = Vec::new();
        ClipboardProvider.search(&Query::parse(text).unwrap(), &mut out);
        out.into_iter().map(|i| i.action).collect()
    }

    #[test]
    fn found_in_the_active_language_and_in_english() {
        let _it = scoped(Lang::It);
        let open = Action::Clipboard(ClipboardCommand::Open);
        for text in ["appunti", "cronologia appunti", "clipboard", "copiati"] {
            assert!(found(text).contains(&open), "{text}");
        }
        assert!(found("cancella appunti").contains(&Action::Clipboard(ClipboardCommand::Clear)));
        assert!(found("calcolatrice").is_empty());
    }
}
