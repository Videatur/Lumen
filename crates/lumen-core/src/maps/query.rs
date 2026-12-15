//! Recognizes place questions in the active language and in English:
//! `mappa Colosseo`, `Colosseo mappa`, `dov'è Walt Disney World`,
//! `dove si trova il Louvre`, `map of Paris`, `where is Big Ben`,
//! `Karte Berlin`, `où se trouve la tour Eiffel`.
//!
//! Only an explicit keyword asks for a place: nothing else typed in the
//! launcher ever leaves the machine.

use super::text::{MapText, keyword_texts};
use crate::i18n;
use crate::util::{strip_suffix_word, strip_word};

/// Places shorter than this are not looked up.
const MIN_PLACE_CHARS: usize = 2;

/// A place asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceQuery {
    /// The place as typed: "Colosseo", "Walt Disney World".
    pub text: String,
}

impl PlaceQuery {
    /// A search for `text` (typed after the maps tag), if long enough.
    pub fn new(text: &str) -> Option<Self> {
        let text = clean(text);
        (text.chars().count() >= MIN_PLACE_CHARS).then(|| Self {
            text: text.to_owned(),
        })
    }

    /// Cache key: the place in lower case, in the interface language
    /// (Geoapify answers in it).
    pub fn key(&self) -> String {
        format!(
            "{}:{}",
            i18n::lang().code(),
            self.text.trim().to_lowercase()
        )
    }
}

/// The place asked for by `raw`, if it is a place question.
pub fn parse_query(raw: &str) -> Option<PlaceQuery> {
    PlaceQuery::new(&split_keyword(raw)?)
}

/// `raw` without its map keyword, before or after (`mappa Colosseo`,
/// `Colosseo mappa`), possibly empty (`mappa`): what follows the maps tag
/// when <kbd>Tab</kbd> makes one.
pub fn split_keyword(raw: &str) -> Option<String> {
    // Typographic apostrophes (`dov’è`) count as straight ones.
    let text = raw.trim().replace(['’', 'ʼ', '`'], "'");
    keyword_texts().find_map(|t| split_in(t, &text))
}

fn split_in(t: &MapText, text: &str) -> Option<String> {
    // The longest keyword wins: `mappa di Roma` is Roma, not `di Roma`.
    let before = t
        .prefixes
        .iter()
        .filter_map(|p| strip_word(text, p).map(|rest| (p.chars().count(), rest)))
        .max_by_key(|&(len, _)| len)
        .map(|(_, rest)| rest);
    let rest = before.or_else(|| t.suffixes.iter().find_map(|s| strip_suffix_word(text, s)))?;
    Some(clean(rest).to_owned())
}

/// The place without the question's punctuation.
fn clean(text: &str) -> &str {
    text.trim().trim_end_matches(['?', '!', '.']).trim()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn place(raw: &str) -> Option<String> {
        parse_query(raw).map(|q| q.text)
    }

    #[test]
    fn italian_questions() {
        let _it = scoped(Lang::It);
        for (raw, expected) in [
            ("mappa Colosseo", "Colosseo"),
            ("Mappa colosseo", "colosseo"),
            ("Colosseo mappa", "Colosseo"),
            ("mappe Colosseo", "Colosseo"),
            ("mappa di Roma", "Roma"),
            ("dov'è Walt Disney World", "Walt Disney World"),
            ("dov’è Walt Disney World?", "Walt Disney World"),
            ("dove si trova il Louvre", "il Louvre"),
            ("indicazioni per Piazza Navona", "Piazza Navona"),
            // English is always understood.
            ("map of Paris", "Paris"),
            ("where is Big Ben", "Big Ben"),
            ("Big Ben map", "Big Ben"),
        ] {
            assert_eq!(place(raw).as_deref(), Some(expected), "{raw}");
        }
    }

    #[test]
    fn other_languages() {
        let de = scoped(Lang::De);
        assert_eq!(place("Karte Berlin").as_deref(), Some("Berlin"));
        assert_eq!(
            place("wo ist der Kölner Dom").as_deref(),
            Some("der Kölner Dom")
        );
        drop(de);
        let _fr = scoped(Lang::Fr);
        assert_eq!(
            place("où se trouve la tour Eiffel").as_deref(),
            Some("la tour Eiffel")
        );
        assert_eq!(place("carte Lyon").as_deref(), Some("Lyon"));
    }

    #[test]
    fn not_questions() {
        let _it = scoped(Lang::It);
        for raw in [
            "mappa",
            "mappa ",
            "mappa a",
            "mappamondo",
            "Colosseo",
            "notepad",
            "dove",
        ] {
            assert_eq!(place(raw), None, "{raw}");
        }
    }

    #[test]
    fn keyword_alone_for_the_tag() {
        let _it = scoped(Lang::It);
        assert_eq!(split_keyword("mappa").as_deref(), Some(""));
        assert_eq!(split_keyword("map").as_deref(), Some(""));
        assert_eq!(split_keyword("mappa Colos").as_deref(), Some("Colos"));
        assert_eq!(split_keyword("Colosseo"), None);
        assert_eq!(split_keyword("mappamondo"), None);
    }

    #[test]
    fn key_ignores_case_and_spaces() {
        let _it = scoped(Lang::It);
        assert_eq!(
            PlaceQuery::new("Colosseo ").unwrap().key(),
            PlaceQuery::new("colosseo").unwrap().key()
        );
        assert_eq!(PlaceQuery::new("a"), None);
    }
}
