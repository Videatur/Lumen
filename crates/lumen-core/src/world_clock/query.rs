//! Recognizes world clock questions in the active language and in
//! English: `ora a Tokyo`, `che ore sono a New York`, `Uhrzeit in Berlin`,
//! `time in Sydney`, `Tokyo time`, or a bare `ora` for the local time.

use super::text::{ClockText, keyword_texts};
use crate::util::{strip_suffix_word, strip_word};

/// A world clock question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClockQuery {
    /// The place asked for; `None` means the local time.
    pub place: Option<String>,
}

fn clean(text: &str) -> &str {
    text.trim().trim_end_matches('?').trim_end()
}

/// The world clock question asked by `raw`, if any.
pub fn parse_query(raw: &str) -> Option<ClockQuery> {
    let text = clean(raw);
    keyword_texts().find_map(|t| parse_in(t, text))
}

/// `rest` without a leading preposition, if a place follows it. Elided
/// prepositions (`f'Londra` in Maltese) need no space.
fn strip_preposition<'a>(t: &ClockText, rest: &'a str) -> Option<&'a str> {
    t.prepositions.iter().find_map(|p| {
        if p.ends_with(['\'', '’']) {
            let stem = &p[..p.len() - p.chars().last().map_or(0, char::len_utf8)];
            let lower = rest.to_lowercase();
            let after = lower.strip_prefix(stem)?;
            let after = after
                .strip_prefix('\'')
                .or_else(|| after.strip_prefix('’'))?;
            let skip = rest.len() - after.len();
            rest.get(skip..).filter(|r| !r.trim().is_empty())
        } else {
            strip_word(rest, p).filter(|r| !r.is_empty())
        }
    })
}

fn parse_in(t: &ClockText, text: &str) -> Option<ClockQuery> {
    for prefix in t.prefixes {
        let Some(rest) = strip_word(text, prefix) else {
            continue;
        };
        let place = clean(strip_preposition(t, rest).unwrap_or(rest));
        return Some(ClockQuery {
            place: (!place.is_empty()).then(|| place.to_owned()),
        });
    }
    t.suffixes
        .iter()
        .find_map(|s| strip_suffix_word(text, s))
        .map(clean)
        .filter(|place| !place.is_empty())
        .map(|place| ClockQuery {
            place: Some(place.to_owned()),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    #[allow(clippy::option_option, reason = "not a question / local / place")]
    fn place_of(raw: &str) -> Option<Option<String>> {
        parse_query(raw).map(|q| q.place)
    }

    #[allow(
        clippy::option_option,
        clippy::unnecessary_wraps,
        reason = "the shape of place_of"
    )]
    fn some(place: &str) -> Option<Option<String>> {
        Some(Some(place.to_owned()))
    }

    #[test]
    fn italian_and_english() {
        let _it = scoped(Lang::It);
        for raw in [
            "ora a Tokyo",
            "Ora Tokyo",
            "che ore sono a Tokyo?",
            "che ora è a Tokyo",
            "orario di Tokyo",
            "fuso orario Tokyo",
            "time in Tokyo",
            "TIME Tokyo",
            "what time is it in Tokyo?",
            "Tokyo time",
            "local time in Tokyo",
        ] {
            assert_eq!(place_of(raw), some("Tokyo"), "{raw}");
        }
        assert_eq!(place_of("ora a New York"), some("New York"));
        for raw in [
            "ora",
            "Che ore sono?",
            "time",
            "what time is it",
            "ora locale",
        ] {
            assert_eq!(place_of(raw), Some(None), "{raw}");
        }
        for raw in [
            "oracle",
            "orari treni",
            "timer",
            "tempo a Roma",
            "note",
            "x",
        ] {
            assert_eq!(place_of(raw), None, "{raw}");
        }
    }

    #[test]
    fn other_languages() {
        let _de = scoped(Lang::De);
        assert_eq!(place_of("Uhrzeit in Berlin"), some("Berlin"));
        assert_eq!(place_of("wie spät ist es in Wien"), some("Wien"));
        assert_eq!(place_of("Tokio Zeit"), some("Tokio"));
        assert_eq!(place_of("ora a Roma"), None, "Italian only in Italian");
        let _fr = scoped(Lang::Fr);
        assert_eq!(place_of("Quelle heure est-il à Londres ?"), some("Londres"));
        let _mt = scoped(Lang::Mt);
        assert_eq!(place_of("il-ħin f'Londra"), some("Londra"));
        let _el = scoped(Lang::El);
        assert_eq!(place_of("ΩΡΑ στο Τόκιο"), some("Τόκιο"));
    }
}
