//! Saved snippets and the entries of the snippet views.

use super::Provider;
use crate::item::SnippetCommand;
use crate::matcher::{self, Query};
use crate::snippets::SnippetStore;
use crate::{Action, ItemKind, SearchItem, i18n};

/// Saved snippets, found by name (Enter copies the code), and the two
/// entries of the snippet views: "Create a snippet" and "Manage snippets",
/// found by their name and keywords in the active language and in English.
#[derive(Debug, Clone)]
pub struct SnippetsProvider {
    store: SnippetStore,
    /// The saved snippets are searched (the result category is on).
    saved: bool,
}

impl SnippetsProvider {
    /// With `saved` off only "Create a snippet" and "Manage snippets"
    /// are found.
    pub fn new(store: SnippetStore, saved: bool) -> Self {
        Self { store, saved }
    }
}

impl Provider for SnippetsProvider {
    fn name(&self) -> &'static str {
        "snippets"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let s = &i18n::t().snippets;
        let snippets = if self.saved {
            self.store.snapshot()
        } else {
            std::sync::Arc::default()
        };
        for snippet in snippets.iter() {
            let Some(score) = matcher::score(query, &snippet.name) else {
                continue;
            };
            out.push(SearchItem {
                id: snippet.id(),
                title: snippet.name.clone(),
                subtitle: snippet.first_line().chars().take(120).collect(),
                kind: ItemKind::Snippet,
                action: Action::CopyToClipboard(snippet.code.clone()),
                secondary_action: None,
                score,
            });
        }
        let entries = [
            (SnippetCommand::Create, s.create_subtitle),
            (SnippetCommand::Manage, s.manage_subtitle),
        ];
        for (command, subtitle) in entries {
            let candidates = i18n::keyword_languages().flat_map(|messages| {
                let text = command.text(messages);
                std::iter::once(text.title).chain(text.keywords.iter().copied())
            });
            let Some(score) = matcher::best_score(query, candidates) else {
                continue;
            };
            out.push(SearchItem {
                id: format!("snippets:{}", command.id()),
                title: command.title().to_owned(),
                subtitle: subtitle.to_owned(),
                kind: ItemKind::Command,
                action: Action::Snippets(command),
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

    fn search(store: &SnippetStore, text: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        SnippetsProvider::new(store.clone(), true).search(&Query::parse(text).unwrap(), &mut out);
        out
    }

    #[test]
    fn create_is_found_by_crea_un_and_english() {
        let _it = scoped(Lang::It);
        let store = SnippetStore::default();
        for text in ["crea un", "snippet", "create snippet", "nuovo snippet"] {
            assert!(
                search(&store, text)
                    .iter()
                    .any(|i| i.action == Action::Snippets(SnippetCommand::Create)),
                "{text}"
            );
        }
        assert!(
            search(&store, "elimina snippet")
                .iter()
                .any(|i| i.action == Action::Snippets(SnippetCommand::Manage))
        );
    }

    #[test]
    fn snippets_copy_their_code() {
        let store = SnippetStore::default();
        store
            .upsert(None, "Firma email", "Cordiali saluti\nMario")
            .unwrap();
        let found = search(&store, "firma");
        assert_eq!(found[0].kind, ItemKind::Snippet);
        assert_eq!(found[0].subtitle, "Cordiali saluti");
        assert_eq!(
            found[0].action,
            Action::CopyToClipboard("Cordiali saluti\nMario".into())
        );
    }
}
