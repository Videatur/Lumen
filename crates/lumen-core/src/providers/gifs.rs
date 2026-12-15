//! The GIF row (`gifs gatti`): <kbd>Enter</kbd> opens the grid of GIFs.

use super::Provider;
use crate::SearchItem;
use crate::gifs::{self, parse_query};
use crate::matcher::Query;

/// The row of a GIF search; the GIFs themselves are downloaded by the UI.
#[derive(Debug, Clone, Copy)]
pub struct GifsProvider {
    /// Without a key, the row asks for one.
    has_key: bool,
}

impl GifsProvider {
    pub fn new(has_key: bool) -> Self {
        Self { has_key }
    }
}

impl Provider for GifsProvider {
    fn name(&self) -> &'static str {
        "gifs"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        if let Some(gifs) = parse_query(query.text) {
            out.push(gifs::row(&gifs, self.has_key));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ItemKind;

    #[test]
    fn row_only_after_a_keyword() {
        let search = |raw: &str| {
            let mut out = Vec::new();
            GifsProvider::new(true).search(&Query::parse(raw).unwrap(), &mut out);
            out
        };
        assert_eq!(search("gifs gatti")[0].kind, ItemKind::Gif);
        assert!(search("gatti").is_empty());
        assert!(search("gif gatti").is_empty());
    }
}
