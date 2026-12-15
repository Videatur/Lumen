//! The places rows (`mappa Colosseo`, `dov'è Walt Disney World`).

use super::Provider;
use crate::SearchItem;
use crate::maps::{self, MapService, parse_query};
use crate::matcher::Query;

/// The places found for a map question: the first one is the top hit,
/// the others are listed under "Maps". Only reads the cache; the UI
/// downloads missing places and searches again.
#[derive(Debug, Clone)]
pub struct MapsProvider {
    service: MapService,
    /// Without a key, the row asks for one.
    has_key: bool,
}

impl MapsProvider {
    /// A provider reading the cache of `service`.
    pub fn new(service: MapService, has_key: bool) -> Self {
        Self { service, has_key }
    }
}

impl Provider for MapsProvider {
    fn name(&self) -> &'static str {
        "maps"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let Some(place) = parse_query(query.text) else {
            return;
        };
        let (lookup, _) = self.service.lookup(&place);
        out.extend(maps::rows(&place, &lookup, self.has_key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};
    use crate::{Action, ItemKind, SystemCommand};

    fn search(raw: &str, has_key: bool) -> Vec<SearchItem> {
        let mut out = Vec::new();
        MapsProvider::new(MapService::default(), has_key)
            .search(&Query::parse(raw).unwrap(), &mut out);
        out
    }

    #[test]
    fn place_rows() {
        let _it = scoped(Lang::It);
        let items = search("mappa Colosseo", true);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, ItemKind::Place);
        assert_eq!(items[0].title, "Colosseo");
        assert_eq!(items[0].subtitle, "Ricerca del luogo…");
        let no_key = search("dov'è il Colosseo", false);
        assert_eq!(
            no_key[0].action,
            Action::System(SystemCommand::LumenSettings)
        );
        assert!(search("Colosseo", true).is_empty());
        assert!(search("notepad", true).is_empty());
    }
}
