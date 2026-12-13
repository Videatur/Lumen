//! The dictionary row (`definisci casa`, `define house`).

use super::Provider;
use crate::dictionary::{self, DICTIONARY_ID, DictionaryService, Lookup, parse_query};
use crate::matcher::Query;
use crate::{Action, ItemKind, SearchItem, i18n};

/// Above everything else, like Wikipedia: it becomes the top hit.
const DICTIONARY_SCORE: u32 = 10_000;
/// Senses copied by Ctrl+Enter.
const COPIED_SENSES: usize = 6;

/// The row of `definisci casa`. Only reads the cache; the UI downloads
/// missing definitions and searches again.
#[derive(Debug, Clone)]
pub struct DictionaryProvider {
    service: DictionaryService,
}

impl DictionaryProvider {
    /// A provider reading the cache of `service`.
    pub fn new(service: DictionaryService) -> Self {
        Self { service }
    }
}

impl Provider for DictionaryProvider {
    fn name(&self) -> &'static str {
        "dictionary"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let Some(word) = parse_query(query.text) else {
            return;
        };
        let t = dictionary::text();
        let (title, subtitle, action, secondary_action) = match self.service.lookup(&word).0 {
            // Enter opens the page; Ctrl+Enter copies the definitions.
            Lookup::Ready(definition) => (
                definition.word.clone(),
                definition.summary().to_owned(),
                Action::OpenUrl(definition.url.clone()),
                Some(Action::CopyToClipboard(definition.to_text(COPIED_SENSES))),
            ),
            // Nothing to show: Enter still opens the dictionary's page.
            Lookup::NotFound => (
                word.clone(),
                i18n::fill(t.no_definition, &word),
                Action::OpenUrl(dictionary::search_url(&word)),
                None,
            ),
            other => {
                let subtitle = if matches!(other, Lookup::Failed(_)) {
                    t.unavailable
                } else {
                    t.loading
                };
                (
                    word.clone(),
                    subtitle.to_owned(),
                    Action::OpenUrl(dictionary::search_url(&word)),
                    None,
                )
            }
        };
        out.push(SearchItem {
            id: DICTIONARY_ID.to_owned(),
            title,
            subtitle,
            kind: ItemKind::Definition,
            action,
            secondary_action,
            score: DICTIONARY_SCORE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(raw: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        DictionaryProvider::new(DictionaryService::default())
            .search(&Query::parse(raw).unwrap(), &mut out);
        out
    }

    #[test]
    fn dictionary_row() {
        let _it = i18n::scoped(i18n::Lang::It);
        let items = search("definisci casa");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "casa");
        assert_eq!(items[0].subtitle, "Ricerca su Wikizionario…");
        assert_eq!(items[0].kind, ItemKind::Definition);
        assert_eq!(
            items[0].action,
            Action::OpenUrl("https://it.wiktionary.org/wiki/casa".into())
        );
        assert!(search("casa").is_empty());
        assert!(search("definisci").is_empty());
    }
}
