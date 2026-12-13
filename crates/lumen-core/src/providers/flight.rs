//! The flight status row (`BA251`, `volo AZ610`).

use super::Provider;
use crate::flight::{self, FLIGHT_ID, FlightService, Lookup, parse_query};
use crate::matcher::Query;
use crate::{Action, ItemKind, SearchItem};

/// A flight number named explicitly (`BA251`, `volo az610`) is the top
/// hit, like the weather.
const EXPLICIT_SCORE: u32 = 10_000;
/// A lower-case code (`a320`, `ba251`) may be something else: below any
/// local match.
const WEAK_SCORE: u32 = 1;

/// The flight row of `BA251`. Only reads the status cache; the UI
/// downloads missing ones and searches again.
#[derive(Debug, Clone)]
pub struct FlightProvider {
    service: FlightService,
}

impl FlightProvider {
    /// A provider reading the cache of `service`.
    pub fn new(service: FlightService) -> Self {
        Self { service }
    }
}

impl Provider for FlightProvider {
    fn name(&self) -> &'static str {
        "flight"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let Some(code) = parse_query(query.text) else {
            return;
        };
        let t = flight::text();
        let number = code.iata();
        let (title, subtitle) = match self.service.lookup(&code).0 {
            Lookup::Ready(f) => (
                format!("{} · {}", f.number, f.airline),
                format!("{} · {}", f.route(), f.status().0),
            ),
            Lookup::Pending => (
                format!("{number} · {}", code.airline.name),
                t.loading.to_owned(),
            ),
            Lookup::NotFound => (
                format!("{number} · {}", code.airline.name),
                t.not_found.to_owned(),
            ),
            Lookup::Failed(_) => (
                format!("{number} · {}", code.airline.name),
                t.unavailable.to_owned(),
            ),
        };
        // Enter shows the flight on FlightAware's map; Ctrl+Enter copies.
        let tracked = code.icao().unwrap_or_else(|| number.clone());
        out.push(SearchItem {
            id: FLIGHT_ID.to_owned(),
            secondary_action: Some(Action::CopyToClipboard(format!("{title}: {subtitle}"))),
            title,
            subtitle,
            kind: ItemKind::Flight,
            action: Action::OpenUrl(format!("https://www.flightaware.com/live/flight/{tracked}")),
            score: if code.explicit {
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
        FlightProvider::new(FlightService::default()).search(&Query::parse(raw).unwrap(), &mut out);
        out
    }

    #[test]
    fn flight_row() {
        let _it = scoped(Lang::It);
        let items = search("BA251");
        assert_eq!(items[0].title, "BA251 · British Airways");
        assert_eq!(items[0].subtitle, "Ricerca del volo…");
        assert_eq!(items[0].score, EXPLICIT_SCORE);
        assert_eq!(
            items[0].action,
            Action::OpenUrl("https://www.flightaware.com/live/flight/BAW251".into())
        );
        assert_eq!(search("ba251")[0].score, WEAK_SCORE);
        assert!(search("notepad").is_empty());
    }
}
