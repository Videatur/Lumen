//! Recognizes Wikipedia questions in the active language and in English:
//! `wiki Bugatti Veyron`, `chi è Dante?`, `cos'è un quasar`,
//! `wer ist Goethe`, `qu'est-ce qu'un trou noir`, `what is a quasar`.
//!
//! Only an explicit keyword asks Wikipedia: nothing else typed in the
//! launcher ever leaves the machine.

use super::text::{WikiText, keyword_texts};

/// Topics shorter than this are not looked up.
const MIN_TOPIC_CHARS: usize = 2;

/// The topic asked for by `raw`, if it is a Wikipedia question.
pub fn parse_query(raw: &str) -> Option<String> {
    // Typographic apostrophes (`cos’è`) count as straight ones.
    let text = raw.trim().replace(['’', 'ʼ', '`'], "'");
    keyword_texts().find_map(|t| parse_in(t, &text))
}

fn parse_in(t: &WikiText, text: &str) -> Option<String> {
    let rest = t
        .prefixes
        .iter()
        .filter_map(|p| strip_keyword(text, p).map(|rest| (p.chars().count(), rest)))
        .max_by_key(|&(len, _)| len)?
        .1;
    let topic = rest.trim().trim_end_matches(['?', '!', '.']).trim_end();
    (topic.chars().count() >= MIN_TOPIC_CHARS).then(|| topic.to_owned())
}

/// `text` without the leading `keyword` (any case) when it is followed by
/// a space, or directly by the topic when it ends with an apostrophe.
fn strip_keyword<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let mut chars = text.char_indices();
    for expected in keyword.chars() {
        let (_, c) = chars.next()?;
        if c != expected && !c.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    let rest = chars.next().map_or("", |(i, _)| &text[i..]);
    (keyword.ends_with('\'') || rest.starts_with(char::is_whitespace)).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn topic(raw: &str) -> Option<String> {
        parse_query(raw)
    }

    #[test]
    fn italian_questions() {
        let _it = scoped(Lang::It);
        for (raw, expected) in [
            ("wiki Bugatti Veyron", "Bugatti Veyron"),
            ("Wikipedia bugatti veyron", "bugatti veyron"),
            ("chi è Dante?", "Dante"),
            ("CHI È Dante", "Dante"),
            ("chi era Garibaldi", "Garibaldi"),
            ("cos'è un quasar?", "un quasar"),
            ("cos’è un quasar", "un quasar"),
            ("che cos'è la fotosintesi", "la fotosintesi"),
            ("cosa è il bosone di Higgs", "il bosone di Higgs"),
            ("who is Ada Lovelace", "Ada Lovelace"),
            ("what is a quasar", "quasar"),
        ] {
            assert_eq!(topic(raw).as_deref(), Some(expected), "{raw}");
        }
    }

    #[test]
    fn not_questions() {
        let _it = scoped(Lang::It);
        for raw in [
            "wiki",
            "wiki ",
            "wiki a",
            "wikipedia",
            "wikiHow",
            "chiesa",
            "cosa",
            "Bugatti Veyron",
            "meteo Roma",
            "chi è ?",
        ] {
            assert_eq!(topic(raw), None, "{raw}");
        }
    }

    #[test]
    fn other_languages() {
        let _de = scoped(Lang::De);
        assert_eq!(topic("Wer ist Goethe?").as_deref(), Some("Goethe"));
        assert_eq!(topic("was ist ein Quasar").as_deref(), Some("ein Quasar"));
        assert_eq!(topic("who was Goethe").as_deref(), Some("Goethe"));
        assert_eq!(topic("chi è Goethe"), None, "Italian only in Italian");
        let _fr = scoped(Lang::Fr);
        assert_eq!(
            topic("qu'est-ce qu'un trou noir ?").as_deref(),
            Some("un trou noir")
        );
        assert_eq!(
            topic("qu'est-ce que la photosynthèse").as_deref(),
            Some("la photosynthèse")
        );
        let _sl = scoped(Lang::Sl);
        assert_eq!(topic("kdo je bil Prešeren").as_deref(), Some("Prešeren"));
        let _el = scoped(Lang::El);
        assert_eq!(topic("ΤΙ ΕΊΝΑΙ κβάζαρ").as_deref(), Some("κβάζαρ"));
    }
}
