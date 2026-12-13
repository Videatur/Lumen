//! World clock rows (`ora a Tokyo`, `time in New York`).

use super::Provider;
use crate::matcher::Query;
use crate::world_clock::answers;
use crate::{Action, ItemKind, SearchItem};

/// Above everything else, like the calculator and the weather; the first
/// place becomes the top hit, suggestions follow in their own section.
const CLOCK_SCORE: u32 = 10_000;

/// The world clock rows of `ora a Tokyo` or a bare `ora`. Local only.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClockProvider;

impl Provider for ClockProvider {
    fn name(&self) -> &'static str {
        "world-clock"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        for (rank, answer) in answers(query.text).into_iter().enumerate() {
            out.push(SearchItem {
                title: answer.title(),
                subtitle: answer.subtitle(),
                kind: ItemKind::Clock,
                action: Action::CopyToClipboard(answer.copied()),
                id: answer.id,
                secondary_action: None,
                score: CLOCK_SCORE - u32::try_from(rank).unwrap_or(0),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn search(raw: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        ClockProvider.search(&Query::parse(raw).unwrap(), &mut out);
        out
    }

    #[test]
    fn rows() {
        let _it = scoped(Lang::It);
        let items = search("ora a Tokyo");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, ItemKind::Clock);
        assert!(items[0].title.ends_with(" · Tokyo"), "{}", items[0].title);
        assert!(matches!(&items[0].action, Action::CopyToClipboard(t) if t.starts_with("Tokyo: ")));
        let suggestions = search("ora a new");
        assert_eq!(suggestions.len(), 3);
        assert!(suggestions[0].score > suggestions[1].score);
        assert!(search("notepad").is_empty());
        let converted = search("8am PST");
        assert_eq!(converted.len(), 1);
        assert!(
            converted[0].title.ends_with(" · Ora locale"),
            "{}",
            converted[0].title
        );
        assert!(
            converted[0].subtitle.starts_with("08:00 PST → "),
            "{}",
            converted[0].subtitle
        );
    }
}
