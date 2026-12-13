//! Recognizes dictionary questions in the active language and in English:
//! `definisci casa`, `significato di albero`, `casa significato`,
//! `define house`, `Bedeutung von Haus`, `définition d'amour`.
//!
//! Only an explicit keyword asks Wiktionary: nothing else typed in the
//! launcher ever leaves the machine.

use super::text::{DictionaryText, keyword_texts};
use crate::util::strip_suffix_word;

/// Words shorter than this are not looked up.
const MIN_CHARS: usize = 2;
/// Longer questions are sentences, not words or expressions.
const MAX_WORDS: usize = 5;

/// The word or expression asked for by `raw`, if it is a dictionary
/// question.
pub fn parse_query(raw: &str) -> Option<String> {
    // Typographic apostrophes (`d’amour`) count as straight ones.
    let text = raw.trim().replace(['’', 'ʼ', '`'], "'");
    let text = text.trim_end_matches(['?', '!', '.', ' ']);
    keyword_texts().find_map(|t| parse_in(t, text))
}

fn parse_in(t: &DictionaryText, text: &str) -> Option<String> {
    let rest = t
        .prefixes
        .iter()
        .filter_map(|p| strip_keyword(text, p).map(|rest| (p.chars().count(), rest)))
        .max_by_key(|&(len, _)| len)
        .map(|(_, rest)| rest)
        .or_else(|| t.suffixes.iter().find_map(|s| strip_suffix_word(text, s)))?;
    let term = rest
        .trim()
        .trim_matches(['"', '«', '»', '“', '”', '„', '\'', ':'])
        .trim();
    let words = term.split_whitespace().count();
    (term.chars().count() >= MIN_CHARS && words <= MAX_WORDS).then(|| term.to_owned())
}

/// `text` without the leading `keyword` (any case) when it is followed by
/// a space, or directly by the word when it ends with an apostrophe.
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

    fn term(raw: &str) -> Option<String> {
        parse_query(raw)
    }

    #[test]
    fn italian_questions() {
        let _it = scoped(Lang::It);
        for (raw, expected) in [
            ("definisci casa", "casa"),
            ("Definisci  Casa ", "Casa"),
            ("definizione di albero", "albero"),
            ("definizione albero", "albero"),
            ("significato di albero", "albero"),
            ("cosa significa serendipità?", "serendipità"),
            ("che cosa significa «resilienza»", "resilienza"),
            ("casa significato", "casa"),
            ("definisci messa in piega", "messa in piega"),
            ("define house", "house"),
            ("meaning of life", "life"),
            ("house meaning", "house"),
        ] {
            assert_eq!(term(raw).as_deref(), Some(expected), "{raw}");
        }
    }

    #[test]
    fn not_questions() {
        let _it = scoped(Lang::It);
        for raw in [
            "definisci",
            "definisci ",
            "definisci a",
            "significato",
            "definiscimi",
            "casa",
            "chi è Dante",
            "significato di una frase molto lunga che non è una parola",
            "definieren Haus",
        ] {
            assert_eq!(term(raw), None, "{raw}");
        }
    }

    #[test]
    fn other_languages() {
        let _de = scoped(Lang::De);
        assert_eq!(term("definiere Haus").as_deref(), Some("Haus"));
        assert_eq!(term("Bedeutung von Haus").as_deref(), Some("Haus"));
        assert_eq!(term("Haus Bedeutung").as_deref(), Some("Haus"));
        assert_eq!(term("define house").as_deref(), Some("house"));
        assert_eq!(term("definisci casa"), None, "Italian only in Italian");
        let _fr = scoped(Lang::Fr);
        assert_eq!(term("définir maison").as_deref(), Some("maison"));
        assert_eq!(term("définition d'amour").as_deref(), Some("amour"));
        assert_eq!(term("définition de maison").as_deref(), Some("maison"));
        assert_eq!(term("signification de maison").as_deref(), Some("maison"));
        let _es = scoped(Lang::Es);
        assert_eq!(term("definición de casa").as_deref(), Some("casa"));
        assert_eq!(term("significado de casa").as_deref(), Some("casa"));
        let _pt = scoped(Lang::Pt);
        assert_eq!(term("definição de casa").as_deref(), Some("casa"));
        let _nl = scoped(Lang::Nl);
        assert_eq!(term("definieer huis").as_deref(), Some("huis"));
        assert_eq!(term("betekenis van huis").as_deref(), Some("huis"));
        let _pl = scoped(Lang::Pl);
        assert_eq!(term("zdefiniuj dom").as_deref(), Some("dom"));
        assert_eq!(term("definicja dom").as_deref(), Some("dom"));
        assert_eq!(term("znaczenie dom").as_deref(), Some("dom"));
        let _sv = scoped(Lang::Sv);
        assert_eq!(term("vad betyder hus").as_deref(), Some("hus"));
    }
}
