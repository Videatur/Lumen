//! Key facts of an article from Wikidata (`Massa: 1.888 kg`,
//! `Data di nascita: 1265`), like the rows under the macOS Spotlight panel.
//!
//! Two requests: the statements of the article's item, then the labels of
//! the properties and items they name, in the active language (Wikidata
//! translates them, so no list of names is kept here).
//! API: <https://www.wikidata.org/w/api.php?action=help&modules=wbgetentities>.

use std::collections::HashMap;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::i18n;
use crate::platform::HttpClient;

/// One row of the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    /// The property's name, capitalized ("Massa").
    pub label: String,
    pub value: String,
}

/// Rows shown at most.
const MAX_FACTS: usize = 6;
/// Values shown at most for a property with several (`occupazione`).
const MAX_VALUES: usize = 3;
/// Statement giving the date a value refers to (population in 2023).
const POINT_IN_TIME: &str = "P585";

/// The properties worth showing, by relevance; the first `MAX_FACTS` that
/// the item has are shown, in this order.
const PROPERTIES: &[&str] = &[
    // People.
    "P569", // date of birth
    "P19",  // place of birth
    "P570", // date of death
    "P20",  // place of death
    "P27",  // country of citizenship
    "P106", // occupation
    // Places.
    "P17",   // country
    "P36",   // capital
    "P1082", // population
    "P2046", // area
    "P2044", // elevation above sea level
    "P38",   // currency
    // Organizations.
    "P571",  // inception
    "P112",  // founded by
    "P159",  // headquarters location
    "P169",  // chief executive officer
    "P1128", // employees
    // Things and works.
    "P176",  // manufacturer
    "P495",  // country of origin
    "P577",  // publication date
    "P50",   // author
    "P57",   // director
    "P175",  // performer
    "P136",  // genre
    "P2067", // mass
    "P2048", // height
    "P2043", // length
    "P2052", // speed
    // Science.
    "P246",  // element symbol
    "P1086", // atomic number
    "P2120", // radius
    "P2583", // distance from Earth
];

/// Symbols of common units; any other unit is named by its label.
const UNIT_SYMBOLS: &[(&str, &str)] = &[
    ("Q11570", "kg"),
    ("Q41803", "g"),
    ("Q191118", "t"),
    ("Q11573", "m"),
    ("Q828224", "km"),
    ("Q174728", "cm"),
    ("Q174789", "mm"),
    ("Q712226", "km²"),
    ("Q25343", "m²"),
    ("Q35852", "ha"),
    ("Q180154", "km/h"),
    ("Q182429", "m/s"),
    ("Q25267", "°C"),
    ("Q11579", "K"),
    ("Q1811", "au"),
    ("Q531", "ly"),
    ("Q12129", "pc"),
    ("Q11229", "%"),
    ("Q4916", "€"),
    ("Q4917", "$"),
    ("Q3710", "ft"),
    ("Q218593", "in"),
    ("Q253276", "mi"),
    ("Q100995", "lb"),
    ("Q11574", "s"),
    ("Q7727", "min"),
    ("Q25235", "h"),
];

/// A statement's value, before its names are known.
#[derive(Debug, Clone, PartialEq)]
enum Raw {
    Item(String),
    /// `+1265-05-14T00:00:00Z` and its precision (9 year, 10 month, 11 day).
    Time(String, u8),
    Quantity {
        amount: f64,
        unit: Option<String>,
    },
    Text(String),
}

fn invalid(what: impl std::fmt::Display) -> Error {
    Error::Platform(format!("unexpected Wikidata data: {what}"))
}

fn claims_url(item: &str) -> String {
    format!(
        "https://www.wikidata.org/w/api.php?action=wbgetentities&format=json\
         &props=claims&ids={item}"
    )
}

fn labels_url(ids: &[String], lang: &str) -> String {
    format!(
        "https://www.wikidata.org/w/api.php?action=wbgetentities&format=json\
         &props=labels&languages={lang}&languagefallback=1&ids={}",
        ids.join("%7C")
    )
}

/// The facts of the Wikidata item `item` (`Q172610`), labelled in the
/// active language. Blocks.
pub(super) fn fetch(http: &dyn HttpClient, item: &str) -> Result<Vec<Fact>> {
    if !is_entity_id(item) {
        return Err(invalid(item));
    }
    let rows = parse_claims(&http.get(&claims_url(item))?, item)?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut ids: Vec<String> = Vec::new();
    for (property, values) in &rows {
        ids.push((*property).to_owned());
        for value in values {
            match value {
                Raw::Item(id) => ids.push(id.clone()),
                Raw::Quantity {
                    unit: Some(unit), ..
                } if symbol(unit).is_none() => {
                    ids.push(unit.clone());
                }
                _ => {}
            }
        }
    }
    ids.sort();
    ids.dedup();
    // The API takes at most 50 ids at once; there are far fewer here.
    ids.truncate(50);
    let labels = parse_labels(&http.get(&labels_url(&ids, i18n::lang().code()))?)?;
    Ok(rows
        .iter()
        .filter_map(|(property, values)| {
            let values: Vec<String> = values
                .iter()
                .filter_map(|v| format_value(v, &labels))
                .collect();
            let label = labels.get(*property)?;
            (!values.is_empty()).then(|| Fact {
                label: capitalize(label),
                value: values.join(", "),
            })
        })
        .collect())
}

fn is_entity_id(id: &str) -> bool {
    let mut chars = id.chars();
    matches!(chars.next(), Some('Q' | 'P' | 'L'))
        && id.len() > 1
        && chars.all(|c| c.is_ascii_digit())
}

/// The values of the wanted properties the item has, in display order.
fn parse_claims(body: &[u8], item: &str) -> Result<Vec<(&'static str, Vec<Raw>)>> {
    let answer: Value = serde_json::from_slice(body).map_err(invalid)?;
    let Some(claims) = answer
        .pointer(&format!("/entities/{item}/claims"))
        .and_then(Value::as_object)
    else {
        return Ok(Vec::new());
    };
    Ok(PROPERTIES
        .iter()
        .filter_map(|&property| {
            let values = select(claims.get(property)?.as_array()?);
            (!values.is_empty()).then_some((property, values))
        })
        .take(MAX_FACTS)
        .collect())
}

/// The values to show among a property's statements: the preferred ones
/// if any (else the normal ones); for a figure that changes over time
/// (population), only the most recent.
fn select(statements: &[Value]) -> Vec<Raw> {
    fn rank(statement: &Value) -> &str {
        statement
            .get("rank")
            .and_then(Value::as_str)
            .unwrap_or("normal")
    }
    let preferred = statements.iter().any(|s| rank(s) == "preferred");
    let mut chosen: Vec<(&Value, Raw)> = statements
        .iter()
        .filter(|s| {
            let r = rank(s);
            r != "deprecated" && (!preferred || r == "preferred")
        })
        .filter_map(|s| Some((s, parse_value(s.get("mainsnak")?)?)))
        .collect();
    if chosen
        .first()
        .is_some_and(|(_, v)| matches!(v, Raw::Quantity { .. }))
        && chosen.len() > 1
    {
        let latest = chosen
            .iter()
            .enumerate()
            .max_by(|(_, (a, _)), (_, (b, _))| point_in_time(a).cmp(&point_in_time(b)))
            .map_or(0, |(i, _)| i);
        chosen = vec![chosen.swap_remove(latest)];
    }
    let limit = match chosen.first() {
        Some((_, Raw::Item(_))) => MAX_VALUES,
        _ => 1,
    };
    chosen.into_iter().take(limit).map(|(_, v)| v).collect()
}

/// When a statement's value held (`+2023-01-01T00:00:00Z`); comparable as
/// text for years 0-9999.
fn point_in_time(statement: &Value) -> Option<&str> {
    statement
        .pointer(&format!(
            "/qualifiers/{POINT_IN_TIME}/0/datavalue/value/time"
        ))
        .and_then(Value::as_str)
}

fn parse_value(snak: &Value) -> Option<Raw> {
    if snak.get("snaktype")?.as_str()? != "value" {
        return None;
    }
    let data = snak.get("datavalue")?;
    let value = data.get("value")?;
    match data.get("type")?.as_str()? {
        "wikibase-entityid" => Some(Raw::Item(value.get("id")?.as_str()?.to_owned())),
        "time" => Some(Raw::Time(
            value.get("time")?.as_str()?.to_owned(),
            u8::try_from(value.get("precision")?.as_u64()?).ok()?,
        )),
        "quantity" => Some(Raw::Quantity {
            amount: value.get("amount")?.as_str()?.parse().ok()?,
            unit: value
                .get("unit")?
                .as_str()?
                .rsplit_once("/entity/")
                .map(|(_, id)| id.to_owned()),
        }),
        "string" => Some(Raw::Text(value.as_str()?.to_owned())),
        _ => None,
    }
}

/// Labels by id, in the language asked for or its fallback.
fn parse_labels(body: &[u8]) -> Result<HashMap<String, String>> {
    let answer: Value = serde_json::from_slice(body).map_err(invalid)?;
    let Some(entities) = answer.get("entities").and_then(Value::as_object) else {
        return Ok(HashMap::new());
    };
    Ok(entities
        .iter()
        .filter_map(|(id, entity)| {
            let label = entity
                .get("labels")?
                .as_object()?
                .values()
                .next()?
                .get("value")?
                .as_str()?;
            Some((id.clone(), label.to_owned()))
        })
        .collect())
}

fn symbol(unit: &str) -> Option<&'static str> {
    UNIT_SYMBOLS
        .iter()
        .find_map(|&(id, symbol)| (id == unit).then_some(symbol))
}

fn format_value(value: &Raw, labels: &HashMap<String, String>) -> Option<String> {
    match value {
        Raw::Item(id) => labels.get(id).cloned(),
        Raw::Time(time, precision) => format_time(time, *precision),
        Raw::Quantity { amount, unit } => {
            let number = format_amount(*amount);
            let unit = unit.as_deref().and_then(|u| {
                symbol(u)
                    .map(str::to_owned)
                    .or_else(|| labels.get(u).cloned())
            });
            Some(match unit {
                Some(unit) => format!("{number} {unit}"),
                None => number,
            })
        }
        Raw::Text(text) => Some(text.clone()),
    }
}

/// `+1265-05-14T00:00:00Z` → the short date of the locale at day
/// precision, else the year alone (`1265`, `-44`).
fn format_time(time: &str, precision: u8) -> Option<String> {
    let negative = time.starts_with('-');
    let mut parts = time.trim_start_matches(['+', '-']).splitn(3, '-');
    let year: u64 = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    let day: u8 = parts.next()?.get(..2)?.parse().ok()?;
    if precision >= 11
        && !negative
        && month > 0
        && day > 0
        && let Ok(year) = u16::try_from(year)
    {
        return Some(i18n::format_date(year, month, day));
    }
    (precision >= 9).then(|| {
        if negative {
            format!("-{year}")
        } else {
            year.to_string()
        }
    })
}

/// Whole numbers with thousands separators, others with a few decimals.
fn format_amount(amount: f64) -> String {
    if amount.fract() == 0.0 && amount.abs() < 1e15 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole number below 1e15"
        )]
        let digits = i18n::format_integer(amount.abs() as u64);
        if amount < 0.0 {
            format!("-{digits}")
        } else {
            digits
        }
    } else {
        i18n::format_number(amount)
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::i18n::{Lang, scoped};

    pub const CLAIMS: &str = r#"{"entities":{"Q172610":{"claims":{
        "P31":[{"rank":"normal","mainsnak":{"snaktype":"value","datavalue":{"type":"wikibase-entityid","value":{"id":"Q3231690"}}}}],
        "P176":[{"rank":"normal","mainsnak":{"snaktype":"value","datavalue":{"type":"wikibase-entityid","value":{"id":"Q2308012"}}}}],
        "P2067":[{"rank":"normal","mainsnak":{"snaktype":"value","datavalue":{"type":"quantity","value":{"amount":"+1888","unit":"http://www.wikidata.org/entity/Q11570"}}}}],
        "P571":[{"rank":"normal","mainsnak":{"snaktype":"value","datavalue":{"type":"time","value":{"time":"+2005-09-01T00:00:00Z","precision":11}}}}],
        "P1082":[
            {"rank":"normal","mainsnak":{"snaktype":"value","datavalue":{"type":"quantity","value":{"amount":"+1000","unit":"1"}}},
             "qualifiers":{"P585":[{"datavalue":{"value":{"time":"+2001-01-01T00:00:00Z"}}}]}},
            {"rank":"normal","mainsnak":{"snaktype":"value","datavalue":{"type":"quantity","value":{"amount":"+2750000","unit":"1"}}},
             "qualifiers":{"P585":[{"datavalue":{"value":{"time":"+2023-01-01T00:00:00Z"}}}]}},
            {"rank":"deprecated","mainsnak":{"snaktype":"value","datavalue":{"type":"quantity","value":{"amount":"+5","unit":"1"}}},
             "qualifiers":{"P585":[{"datavalue":{"value":{"time":"+2024-01-01T00:00:00Z"}}}]}}],
        "P106":[
            {"rank":"normal","mainsnak":{"snaktype":"value","datavalue":{"type":"wikibase-entityid","value":{"id":"Q1"}}}},
            {"rank":"normal","mainsnak":{"snaktype":"somevalue"}},
            {"rank":"normal","mainsnak":{"snaktype":"value","datavalue":{"type":"wikibase-entityid","value":{"id":"Q2"}}}}]
    }}}}"#;

    pub const LABELS: &str = r#"{"entities":{
        "P176":{"labels":{"it":{"language":"it","value":"produttore"}}},
        "P2067":{"labels":{"it":{"language":"it","value":"massa"}}},
        "P571":{"labels":{"it":{"language":"it","value":"data di fondazione o creazione"}}},
        "P1082":{"labels":{"it":{"language":"it","value":"popolazione"}}},
        "P106":{"labels":{"it":{"language":"it","value":"occupazione"}}},
        "Q1":{"labels":{"it":{"language":"it","value":"poeta"}}},
        "Q2":{"labels":{"it":{"language":"en","value":"politician"}}},
        "Q2308012":{"labels":{"it":{"language":"it","value":"Bugatti Automobiles"}}}
    },"success":1}"#;

    struct FakeHttp(Mutex<Vec<String>>);

    impl HttpClient for FakeHttp {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            self.0.lock().unwrap().push(url.to_owned());
            Ok(if url.contains("props=claims") {
                CLAIMS
            } else {
                LABELS
            }
            .as_bytes()
            .to_vec())
        }
    }

    #[test]
    fn facts_in_order_and_labelled() {
        let _it = scoped(Lang::It);
        let http = FakeHttp(Mutex::default());
        let facts = fetch(&http, "Q172610").unwrap();
        let rows: Vec<(&str, &str)> = facts
            .iter()
            .map(|f| (f.label.as_str(), f.value.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Occupazione", "poeta, politician"),
                ("Popolazione", "2.750.000"),
                (
                    "Data di fondazione o creazione",
                    i18n::format_date(2005, 9, 1).as_str()
                ),
                ("Produttore", "Bugatti Automobiles"),
                ("Massa", "1.888 kg"),
            ]
        );
        let calls = http.0.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls[1].contains("languages=it&"));
        assert!(
            !calls[1].contains("Q11570"),
            "known units are not looked up"
        );
    }

    #[test]
    fn times() {
        let _it = scoped(Lang::It);
        assert_eq!(
            format_time("+1265-00-00T00:00:00Z", 9).as_deref(),
            Some("1265")
        );
        assert_eq!(
            format_time("-0044-03-15T00:00:00Z", 11).as_deref(),
            Some("-44")
        );
        assert_eq!(format_time("+1900-01-01T00:00:00Z", 7), None);
        assert_eq!(
            format_time("+1952-03-11T00:00:00Z", 11),
            Some(i18n::format_date(1952, 3, 11))
        );
    }

    #[test]
    fn amounts_and_ids() {
        let _it = scoped(Lang::It);
        assert_eq!(format_amount(1888.0), "1.888");
        assert_eq!(format_amount(-12.0), "-12");
        assert_eq!(format_amount(408.47), "408,47");
        assert!(is_entity_id("Q172610"));
        assert!(!is_entity_id("Q1&x=y"));
        assert!(!is_entity_id("Q"));
        assert_eq!(capitalize("massa"), "Massa");
    }
}
