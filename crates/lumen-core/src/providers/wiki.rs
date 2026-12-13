//! The Wikipedia row (`wiki Bugatti Veyron`, `chi è Dante`).

use super::Provider;
use crate::matcher::Query;
use crate::wiki::{self, Lookup, WIKI_ID, WikiService, parse_query};
use crate::{Action, ItemKind, SearchItem, i18n};

/// Above everything else, like the weather: it becomes the top hit.
const WIKI_SCORE: u32 = 10_000;

/// The Wikipedia row of `wiki Bugatti Veyron`. Only reads the article
/// cache; the UI downloads missing articles and searches again.
#[derive(Debug, Clone)]
pub struct WikiProvider {
    service: WikiService,
}

impl WikiProvider {
    /// A provider reading the cache of `service`.
    pub fn new(service: WikiService) -> Self {
        Self { service }
    }
}

impl Provider for WikiProvider {
    fn name(&self) -> &'static str {
        "wiki"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let Some(topic) = parse_query(query.text) else {
            return;
        };
        let t = wiki::text();
        let (title, subtitle, action, secondary_action) = match self.service.lookup(&topic).0 {
            // Enter opens the article; Ctrl+Enter copies its introduction.
            Lookup::Ready(article) => (
                article.title.clone(),
                article.summary().to_owned(),
                Action::OpenUrl(article.url.clone()),
                Some(Action::CopyToClipboard(article.extract.clone())),
            ),
            other => {
                let subtitle = match other {
                    Lookup::NotFound => i18n::fill(t.no_article, &topic),
                    Lookup::Failed(_) => t.unavailable.to_owned(),
                    _ => t.loading.to_owned(),
                };
                (
                    topic.clone(),
                    subtitle,
                    Action::CopyToClipboard(topic),
                    None,
                )
            }
        };
        out.push(SearchItem {
            id: WIKI_ID.to_owned(),
            title,
            subtitle,
            kind: ItemKind::Knowledge,
            action,
            secondary_action,
            score: WIKI_SCORE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(raw: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        WikiProvider::new(WikiService::default()).search(&Query::parse(raw).unwrap(), &mut out);
        out
    }

    #[test]
    fn wiki_row() {
        let _it = i18n::scoped(i18n::Lang::It);
        let items = search("chi è Dante?");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Dante");
        assert_eq!(items[0].subtitle, "Ricerca su Wikipedia…");
        assert_eq!(items[0].kind, ItemKind::Knowledge);
        assert!(search("Dante").is_empty());
        assert!(search("wiki").is_empty());
    }
}
