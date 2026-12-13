//! Recognizes flight numbers: `BA251`, `BAW251`, `U2 1234`, `volo az610`,
//! `flight LH 400`.
//!
//! The airline designator must be a known one (IATA or ICAO code, from an
//! embedded table), so that ordinary searches are not taken for flights.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::text::keyword_texts;

/// `IATA\tICAO\tname` per line; `#` starts a comment.
const AIRLINES: &str = include_str!("airlines.tsv");

/// An airline of the embedded table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Airline {
    pub iata: &'static str,
    /// Empty when unknown.
    pub icao: &'static str,
    pub name: &'static str,
}

struct Table {
    by_iata: HashMap<&'static str, Airline>,
    by_icao: HashMap<&'static str, Airline>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let mut table = Table {
        by_iata: HashMap::new(),
        by_icao: HashMap::new(),
    };
    for line in AIRLINES.lines().filter(|l| !l.starts_with('#')) {
        let mut parts = line.split('\t');
        let (Some(iata), Some(icao), Some(name)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let airline = Airline { iata, icao, name };
        table.by_iata.insert(iata, airline);
        if !icao.is_empty() {
            table.by_icao.insert(icao, airline);
        }
    }
    table
});

/// A recognized flight number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlightCode {
    pub airline: Airline,
    /// Digits and optional suffix letter, as typed ("251", "1234A").
    pub number: String,
    /// The user named it explicitly: with a keyword (`volo BA251`) or with
    /// the designator in capitals (`BA251`). Other matches (`ba251`) are
    /// only looked up once their row is selected.
    pub explicit: bool,
}

impl FlightCode {
    /// "BA251": the IATA form, used as the cache key and shown to the user.
    pub fn iata(&self) -> String {
        format!("{}{}", self.airline.iata, self.number)
    }

    /// "BAW251", the radio call sign of most airlines; `None` when the
    /// ICAO designator is unknown.
    pub fn icao(&self) -> Option<String> {
        (!self.airline.icao.is_empty()).then(|| format!("{}{}", self.airline.icao, self.number))
    }
}

/// The flight number asked for by `raw`, if any.
pub fn parse_query(raw: &str) -> Option<FlightCode> {
    let text = raw.trim();
    for t in keyword_texts() {
        for keyword in t.prefixes {
            if let Some(rest) = strip_keyword(text, keyword)
                && let Some(mut code) = parse_code(rest.trim())
            {
                code.explicit = true;
                return Some(code);
            }
        }
    }
    parse_code(text)
}

/// `text` without the leading `keyword` (any case) followed by a space.
fn strip_keyword<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let head = text.get(..keyword.len())?;
    let rest = &text[keyword.len()..];
    (head.eq_ignore_ascii_case(keyword) || head.to_lowercase() == keyword)
        .then_some(rest)
        .filter(|r| r.starts_with(char::is_whitespace))
}

/// `BA251`, `BAW 251`, `u2-1234`, `LH400A`.
fn parse_code(text: &str) -> Option<FlightCode> {
    if text.len() > 12 || !text.is_ascii() {
        return None;
    }
    let compact: String = text.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    // At most one separator, and only between designator and number.
    if text.len() - compact.len() > 1 {
        return None;
    }
    let upper = compact.to_ascii_uppercase();
    let table = &*TABLE;
    // An ICAO designator is three letters; otherwise two characters.
    let (airline, designator_len) = if upper.len() > 3
        && upper[..3].bytes().all(|b| b.is_ascii_uppercase())
        && let Some(airline) = table.by_icao.get(&upper[..3])
    {
        (*airline, 3)
    } else {
        (*table.by_iata.get(upper.get(..2)?)?, 2)
    };
    let number = &upper[designator_len..];
    let digits = number.trim_end_matches(|c: char| c.is_ascii_uppercase());
    let suffix = number.len() - digits.len();
    if !(1..=4).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) || suffix > 1
    {
        return None;
    }
    // The separator, if any, must be right after the designator.
    if let Some(sep) = text.find([' ', '-'])
        && text[..sep].len() != designator_len
    {
        return None;
    }
    let explicit = compact[..designator_len]
        .bytes()
        .all(|b| !b.is_ascii_lowercase());
    Some(FlightCode {
        airline,
        number: number.to_owned(),
        explicit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn code(raw: &str) -> Option<(String, bool)> {
        parse_query(raw).map(|c| (c.iata(), c.explicit))
    }

    #[test]
    fn flight_numbers() {
        let _it = scoped(Lang::It);
        assert_eq!(code("BA251"), Some(("BA251".into(), true)));
        assert_eq!(code("BAW251"), Some(("BA251".into(), true)));
        assert_eq!(code(" BA 251 "), Some(("BA251".into(), true)));
        assert_eq!(code("U2-1234"), Some(("U21234".into(), true)));
        assert_eq!(code("LH400A"), Some(("LH400A".into(), true)));
        assert_eq!(code("az610"), Some(("AZ610".into(), false)));
        assert_eq!(code("volo az610"), Some(("AZ610".into(), true)));
        assert_eq!(code("Volo ITY 610"), Some(("AZ610".into(), true)));
        assert_eq!(code("flight ba251"), Some(("BA251".into(), true)));
        let ba = parse_query("BA251").unwrap();
        assert_eq!(ba.icao().as_deref(), Some("BAW251"));
        assert_eq!(ba.airline.name, "British Airways");
    }

    #[test]
    fn not_flight_numbers() {
        let _it = scoped(Lang::It);
        for raw in [
            "",
            "ba",
            "BA",
            "BA12345",
            "notepad",
            "B A251",
            "BA 2 51",
            "BA251XY",
            "volo",
            "volo notepad",
            "BAW",
            "1234",
            "ba251.txt",
        ] {
            assert_eq!(code(raw), None, "{raw}");
        }
    }
}
