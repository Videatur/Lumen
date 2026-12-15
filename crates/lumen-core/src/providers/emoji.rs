//! The emoji row (`emoji cuore`): <kbd>Enter</kbd> opens the grid of emoji.

use super::Provider;
use crate::SearchItem;
use crate::emoji::{self, parse_query};
use crate::matcher::Query;

/// The row of an emoji search; the emoji themselves are in the UI's grid.
#[derive(Debug, Clone, Copy)]
pub struct EmojiProvider;

impl Provider for EmojiProvider {
    fn name(&self) -> &'static str {
        "emoji"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        if let Some(words) = parse_query(query.text) {
            out.push(emoji::row(&words));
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
            EmojiProvider.search(&Query::parse(raw).unwrap(), &mut out);
            out
        };
        assert_eq!(search("emoji cuore")[0].kind, ItemKind::Emoji);
        assert_eq!(search("emojis cuore")[0].title, "cuore");
        assert!(search("cuore").is_empty());
        assert!(search("emoji").is_empty());
    }
}
