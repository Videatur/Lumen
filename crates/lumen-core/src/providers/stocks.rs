//! The stock quote row (`AAPL`, `azioni apple`).

use super::Provider;
use crate::matcher::Query;
use crate::stocks::{self, Lookup, STOCK_ID, StockService, Target, parse_query};
use crate::{Action, ItemKind, SearchItem};

/// A stock named explicitly (`AAPL`, `azioni apple`) is the top hit, like
/// the weather.
const EXPLICIT_SCORE: u32 = 10_000;
/// A lower-case symbol (`aapl`) may be something else: below any local
/// match.
const WEAK_SCORE: u32 = 1;

/// The stock row. Only reads the quote cache; the UI downloads missing
/// quotes and searches again.
#[derive(Debug, Clone)]
pub struct StockProvider {
    service: StockService,
}

impl StockProvider {
    /// A provider reading the cache of `service`.
    pub fn new(service: StockService) -> Self {
        Self { service }
    }
}

impl Provider for StockProvider {
    fn name(&self) -> &'static str {
        "stocks"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let Some(stock) = parse_query(query.text) else {
            return;
        };
        let t = stocks::text();
        let (title, subtitle, symbol) = match self.service.lookup(&stock).0 {
            Lookup::Ready(q) => (
                format!("{} · {}", q.symbol, q.name),
                q.summary(),
                Some(q.symbol.clone()),
            ),
            Lookup::Pending => (stock.label(), t.loading.to_owned(), None),
            Lookup::NotFound => (stock.label(), t.not_found.to_owned(), None),
            Lookup::Failed(_) => (stock.label(), t.unavailable.to_owned(), None),
        };
        let symbol = symbol.or_else(|| match &stock.target {
            Target::Symbol(s) => Some(s.clone()),
            Target::Name(_) => None,
        });
        // Enter opens the quote page; Ctrl+Enter copies the quote.
        let action = Action::OpenUrl(
            symbol
                .as_deref()
                .map_or_else(|| stocks::lookup_page(&title), stocks::quote_page),
        );
        out.push(SearchItem {
            id: STOCK_ID.to_owned(),
            secondary_action: Some(Action::CopyToClipboard(format!("{title}: {subtitle}"))),
            title,
            subtitle,
            kind: ItemKind::Stock,
            action,
            score: if stock.explicit {
                EXPLICIT_SCORE
            } else {
                WEAK_SCORE
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn search(raw: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        StockProvider::new(StockService::default()).search(&Query::parse(raw).unwrap(), &mut out);
        out
    }

    #[test]
    fn stock_row() {
        let _it = scoped(Lang::It);
        let items = search("AAPL");
        assert_eq!(items[0].title, "AAPL · Apple Inc.");
        assert_eq!(items[0].subtitle, "Ricerca del titolo…");
        assert_eq!(items[0].kind, ItemKind::Stock);
        assert_eq!(items[0].score, EXPLICIT_SCORE);
        assert_eq!(
            items[0].action,
            Action::OpenUrl("https://finance.yahoo.com/quote/AAPL".into())
        );
        assert_eq!(search("aapl")[0].score, WEAK_SCORE);
        assert_eq!(search("azioni apple")[0].title, "apple");
        assert!(search("notepad").is_empty());
    }
}
