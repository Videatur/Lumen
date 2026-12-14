//! Spotlight-style unit and currency conversion.
//!
//! A quantity alone converts to the most useful unit for a metric
//! (European) user: `7km` → "4,35 miglia", `70 kg` → libbre, `7 usd` →
//! euro. An explicit target can follow `->`, `=` or a connector word of
//! the active language or English (`7 km in yd`, `100 € in $`, `7 km nach
//! mi`). Every conversion also lists a few other units of the same kind
//! for the launcher's detail panel. Numbers and names follow the active
//! locale (see [`crate::i18n`]).

pub mod currency;
mod names;
pub mod units;

use std::sync::Arc;

use crate::config::ConverterConfig;
use crate::i18n;
pub use currency::{Rates, RatesStore};
pub use units::Category;
use units::Unit;

/// Id of the conversion row, so the UI can attach the detail panel to it.
pub const CONVERSION_ID: &str = "converter";

/// How many other units or currencies the detail panel lists.
const DETAIL_COUNT: usize = 4;

/// Symbols separating the quantity from an explicit target, in any language.
const ARROWS: [&str; 3] = ["->", "→", "="];

/// Whether `word` separates a quantity from its target.
fn is_connector(word: &str) -> bool {
    let word = word.to_lowercase();
    ARROWS.contains(&word.as_str())
        || i18n::keyword_languages().any(|m| m.connectors.contains(&word.as_str()))
}

/// A computed conversion, formatted for display in the active locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion {
    pub category: Category,
    /// The typed quantity, e.g. "7 chilometri".
    pub from: String,
    /// The answer, e.g. "4,35 miglia".
    pub result: String,
    /// The answer's number alone, e.g. "4,35".
    pub value: String,
    /// Other units: (number, unit name).
    pub others: Vec<(String, String)>,
    /// Source of the data (exchange-rate date), if any.
    pub note: Option<String>,
}

/// Converts typed quantities. Cheap to clone; the rates are shared with
/// whoever refreshes them.
#[derive(Debug, Clone)]
pub struct Converter {
    rates: RatesStore,
    /// Default target currency (`EUR`).
    home: String,
    /// Currencies listed in the detail panel, in order.
    currencies: Arc<[String]>,
}

impl Converter {
    /// A converter with the home currency and the listed currencies of
    /// `config`, reading exchange rates from `rates`.
    pub fn new(config: &ConverterConfig, rates: RatesStore) -> Self {
        Self {
            rates,
            home: config.currency.to_ascii_uppercase(),
            currencies: config
                .currencies
                .iter()
                .map(|c| c.to_ascii_uppercase())
                .collect(),
        }
    }

    /// The exchange rates, shared with the code that downloads them.
    pub fn rates(&self) -> &RatesStore {
        &self.rates
    }

    /// Converts `text` if it is a quantity (with an optional target).
    pub fn convert(&self, text: &str) -> Option<Conversion> {
        let text = text.trim();
        let rates = self.rates.get();

        // A leading currency symbol: `$7`, `€ 7,50 in $`.
        let (symbol, text) = match currency::SYMBOLS
            .iter()
            .find(|(symbol, _)| text.starts_with(symbol))
        {
            Some((symbol, code)) => (Some(*code), text[symbol.len()..].trim_start()),
            None => (None, text),
        };
        let (amount, rest) = split_amount(text)?;
        let rest = rest.trim();
        if let Some(code) = symbol {
            let rates = rates.as_deref()?;
            let target = if rest.is_empty() {
                None
            } else {
                let target = strip_connector(rest)?;
                Some(currency::lookup(target, &normalize_unit(target), rates)?)
            };
            return self.convert_currency(amount, code, target.as_deref(), rates);
        }
        if rest.is_empty() {
            return None;
        }

        let words: Vec<&str> = rest.split_whitespace().collect();
        for (i, word) in words.iter().enumerate().skip(1) {
            if !is_connector(word) || i + 1 == words.len() {
                continue;
            }
            let source = words[..i].join(" ");
            let target = words[i + 1..].join(" ");
            if let Some(found) = self.resolve(amount, &source, Some(&target), rates.as_deref()) {
                return Some(found);
            }
        }
        self.resolve(amount, &words.join(" "), None, rates.as_deref())
    }

    fn resolve(
        &self,
        amount: f64,
        source: &str,
        target: Option<&str>,
        rates: Option<&Rates>,
    ) -> Option<Conversion> {
        let token = normalize_unit(source);
        if let Some(unit) = units::lookup(&token, target.is_some()) {
            let Some(target) = target else {
                return convert_unit(amount, unit, None);
            };
            let target_token = normalize_unit(target);
            let to = units::lookup_beside(&target_token, unit, true)?;
            // "Degrees" next to an angle unit is an angle, not a temperature.
            let unit = units::lookup_beside(&token, to, true).unwrap_or(unit);
            return convert_unit(amount, unit, Some(to));
        }
        let rates = rates?;
        let code = currency::lookup(source, &token, rates)?;
        let target = match target {
            Some(t) => Some(currency::lookup(t, &normalize_unit(t), rates)?),
            None => None,
        };
        self.convert_currency(amount, code.as_str(), target.as_deref(), rates)
    }

    fn convert_currency(
        &self,
        amount: f64,
        from: &str,
        to: Option<&str>,
        rates: &Rates,
    ) -> Option<Conversion> {
        let to = match to {
            Some(to) => to.to_owned(),
            None if from != self.home && rates.has(&self.home) => self.home.clone(),
            None => self
                .currencies
                .iter()
                .find(|c| **c != from && rates.has(c))?
                .clone(),
        };
        let result = rates.convert(amount, from, &to)?;
        if !result.is_finite() {
            return None;
        }
        let value = format_money(result);
        let others = self
            .currencies
            .iter()
            .filter(|c| **c != from && **c != to)
            .filter_map(|c| {
                let v = rates.convert(amount, from, c)?;
                Some((format_money(v), currency::name(c, v)))
            })
            .take(DETAIL_COUNT)
            .collect();
        Some(Conversion {
            category: Category::Currency,
            from: format!("{} {}", format_number(amount), currency::name(from, amount)),
            result: format!("{value} {}", currency::name(&to, result)),
            value,
            others,
            note: Some(i18n::fill(i18n::t().rates_note, rates.display_date())),
        })
    }
}

fn convert_unit(
    amount: f64,
    unit: &'static Unit,
    target: Option<&'static Unit>,
) -> Option<Conversion> {
    let target = target.unwrap_or_else(|| unit.default_target());
    if target.category != unit.category || target.id == unit.id {
        return None;
    }
    let base = unit.to_base(amount);
    let result = target.from_base(base);
    if !result.is_finite() {
        return None;
    }
    let value = format_number(result);
    let others = unit
        .detail_units(target)
        .map(|other| {
            let v = other.from_base(base);
            (format_number(v), other.name(v).to_owned())
        })
        .take(DETAIL_COUNT)
        .collect();
    Some(Conversion {
        category: unit.category,
        from: format!("{} {}", format_number(amount), unit.name(amount)),
        result: format!("{value} {}", target.name(result)),
        value,
        others,
        note: None,
    })
}

/// Removes a leading connector (`in $` → `$`).
fn strip_connector(text: &str) -> Option<&str> {
    let (first, rest) = text.split_once(char::is_whitespace)?;
    is_connector(first)
        .then(|| rest.trim())
        .filter(|r| !r.is_empty())
}

/// Lower case, `²`/`³` as `2`/`3`, single spaces.
pub(crate) fn normalize_unit(text: &str) -> String {
    let text = text.to_lowercase().replace('²', "2").replace('³', "3");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A leading number, optionally times π (`π rad`, `2pi rad`, `0,5 π rad`).
fn split_amount(text: &str) -> Option<(f64, &str)> {
    let (number, rest) = match split_number(text) {
        Some((number, rest)) => (Some(number), rest),
        None => (None, text),
    };
    let after_pi = rest.trim_start();
    let after_pi = after_pi
        .strip_prefix('π')
        .or_else(|| {
            after_pi
                .strip_prefix("pi")
                .or_else(|| after_pi.strip_prefix("PI"))
        })
        .filter(|r| r.is_empty() || r.starts_with(char::is_whitespace));
    match (number, after_pi) {
        (number, Some(r)) => Some((number.unwrap_or(1.0) * std::f64::consts::PI, r)),
        (Some(number), None) => Some((number, rest)),
        (None, None) => None,
    }
}

/// Splits a leading number (`7`, `-3,5`, `1.234,5`, `.5`) from the rest.
fn split_number(text: &str) -> Option<(f64, &str)> {
    let digits_start = usize::from(text.starts_with(['-', '+']));
    let end = text[digits_start..]
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .map_or(text.len(), |i| i + digits_start);
    let number = &text[..end];
    if !number.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    // With both separators the last one is the decimal point
    // (`1.234,5`, `1,234.5`); a lone one is always decimal.
    let decimal = number.rfind(['.', ',']);
    let mut plain = String::with_capacity(number.len());
    for (i, c) in number.char_indices() {
        match c {
            '.' | ',' if Some(i) == decimal => plain.push('.'),
            '.' | ',' => {}
            c => plain.push(c),
        }
    }
    let value: f64 = plain.parse().ok()?;
    value.is_finite().then_some((value, &text[end..]))
}

pub use crate::i18n::format_number;

/// Two decimals in the active number format (`6,25`, `1.234,50` in Italian).
pub fn format_money(x: f64) -> String {
    i18n::format_fixed(x, 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn converter() -> Converter {
        let rates = RatesStore::default();
        rates.set(currency::tests::sample());
        Converter::new(&ConverterConfig::default(), rates)
    }

    fn result(text: &str) -> Option<String> {
        converter().convert(text).map(|c| c.result)
    }

    #[test]
    fn numbers() {
        let _it = scoped(Lang::It);
        assert_eq!(format_number(4.349_598), "4,35");
        assert_eq!(format_number(7655.293), "7.655,29");
        assert_eq!(format_number(275_590.55), "275.591");
        assert_eq!(format_number(0.0254), "0,0254");
        assert_eq!(format_number(1000.0), "1.000");
        assert_eq!(format_number(-40.0), "-40");
        assert_eq!(format_money(1234.5), "1.234,50");
        assert_eq!(format_money(-0.001), "0,00");
        assert_eq!(split_number("1.234,5 km"), Some((1234.5, " km")));
        assert_eq!(split_number("7,5kg"), Some((7.5, "kg")));
        assert_eq!(split_number("-3 °C"), Some((-3.0, " °C")));
        assert_eq!(split_number("km"), None);
    }

    #[test]
    fn implicit_units() {
        let _it = scoped(Lang::It);
        assert_eq!(result("7km").as_deref(), Some("4,35 miglia"));
        assert_eq!(result("7 mi").as_deref(), Some("11,27 chilometri"));
        assert_eq!(result("1 mile").as_deref(), Some("1,61 chilometri"));
        assert_eq!(result("70 kg").as_deref(), Some("154,32 libbre"));
        assert_eq!(result("100°F").as_deref(), Some("37,78 gradi Celsius"));
        assert_eq!(result("20 °C").as_deref(), Some("68 gradi Fahrenheit"));
        assert_eq!(result("3 in").as_deref(), Some("7,62 centimetri"));
        assert_eq!(result("100 km/h").as_deref(), Some("62,14 miglia orarie"));
        assert_eq!(result("50 m²").as_deref(), Some("538,2 piedi quadrati"));
        assert_eq!(result("2 litri").as_deref(), Some("0,5283 galloni USA"));
        assert_eq!(result("1 fl oz").as_deref(), Some("29,57 millilitri"));
        assert_eq!(result("1 tsp").as_deref(), Some("4,93 millilitri"));
        assert_eq!(result("2 cucchiai").as_deref(), Some("29,57 millilitri"));
        assert_eq!(
            result("1 cucchiaio in cucchiaini").as_deref(),
            Some("3 cucchiaini")
        );
    }

    #[test]
    fn spotlight_categories() {
        let _it = scoped(Lang::It);
        for (text, expected) in [
            ("1 gb in mb", "1.000 megabyte"),
            ("1 gib", "1,07 gigabyte"),
            ("100 mbit in mb", "12,5 megabyte"),
            ("2 h", "120 minuti"),
            ("90 min in h", "1,5 ore"),
            ("1 settimana in giorni", "7 giorni"),
            ("100 cv", "73,55 chilowatt"),
            ("1 hp in w", "745,7 watt"),
            ("500 kcal", "2.092 chilojoule"),
            ("1 kwh in kj", "3.600 chilojoule"),
            ("2 bar", "29,01 psi"),
            ("1 atm in hpa", "1.013,25 ettopascal"),
            ("6 l/100 km", "39,2 miglia per gallone USA"),
            ("30 mpg in l/100 km", "7,84 litri per 100 km"),
            ("20 km/l in l/100km", "5 litri per 100 km"),
            ("1 rad", "57,3 gradi"),
            ("1 giro in gradi angolari", "360 gradi"),
            ("10 n", "2,25 libbre forza"),
            ("1 gallone imperiale", "4,55 litri"),
            ("1 pinta imperiale in ml", "568,26 millilitri"),
            ("1 anno luce in km", "9.460.730.472.581 chilometri"),
            ("500 mg", "0,5 grammi"),
            ("1 carato", "0,2 grammi"),
        ] {
            assert_eq!(result(text).as_deref(), Some(expected), "{text}");
        }
        // Zero litres per 100 km has no equivalent.
        assert_eq!(result("0 l/100 km"), None);
        // "3d" is an app name, not three days.
        assert_eq!(result("3d"), None);
        let _de = scoped(Lang::De);
        assert_eq!(result("2 Stunden").as_deref(), Some("120 Minuten"));
        assert_eq!(result("1 GB in MB").as_deref(), Some("1.000 Megabyte"));
    }

    #[test]
    fn explicit_targets() {
        let _it = scoped(Lang::It);
        assert_eq!(result("7 km in m").as_deref(), Some("7.000 metri"));
        assert_eq!(result("7 km to yards").as_deref(), Some("7.655,29 iarde"));
        assert_eq!(result("5 in in cm").as_deref(), Some("12,7 centimetri"));
        assert_eq!(result("20 c in f").as_deref(), Some("68 gradi Fahrenheit"));
        assert_eq!(result("1 kg a g").as_deref(), Some("1.000 grammi"));
        // Different kinds do not convert.
        assert_eq!(result("7 km in kg"), None);
    }

    #[test]
    fn currencies() {
        let _it = scoped(Lang::It);
        assert_eq!(result("7 usd").as_deref(), Some("6,25 euro"));
        assert_eq!(result("7 USD").as_deref(), Some("6,25 euro"));
        assert_eq!(result("$7").as_deref(), Some("6,25 euro"));
        assert_eq!(result("7$").as_deref(), Some("6,25 euro"));
        assert_eq!(result("10 euro").as_deref(), Some("11,20 dollari USA"));
        assert_eq!(
            result("€ 10 in £").as_deref(),
            Some("8,80 sterline britanniche")
        );
        assert_eq!(
            result("7 usd in gbp").as_deref(),
            Some("5,50 sterline britanniche")
        );
        assert_eq!(result("1 dollaro").as_deref(), Some("0,89 euro"));
        let c = converter().convert("7 usd").unwrap();
        let names: Vec<_> = c.others.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "sterline britanniche",
                "franchi svizzeri",
                "yen giapponesi",
                "dollari canadesi"
            ]
        );
        assert_eq!(c.from, "7 dollari USA");
        assert!(c.note.unwrap().contains("11/12/2026"));
    }

    #[test]
    fn detail_units() {
        let _it = scoped(Lang::It);
        let c = converter().convert("7km").unwrap();
        let names: Vec<_> = c.others.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(names, ["metri", "centimetri", "iarde", "piedi"]);
        assert_eq!(c.from, "7 chilometri");
        assert_eq!(c.value, "4,35");
    }

    #[test]
    fn not_conversions() {
        let _it = scoped(Lang::It);
        for text in [
            "7",
            "notepad",
            "7 all",
            "2023 report",
            "7 a",
            "1st",
            "7k",
            "7 c",
        ] {
            assert_eq!(result(text), None, "{text}");
        }
        // Without rates, currencies are simply not recognized.
        let offline = Converter::new(&ConverterConfig::default(), RatesStore::default());
        assert_eq!(offline.convert("7 usd"), None);
        assert!(offline.convert("7 km").is_some());
    }

    #[test]
    fn angles() {
        let _it = scoped(Lang::It);
        for (text, expected) in [
            ("90 gradi in radianti", "1,57 radianti"),
            ("90° in rad", "1,57 radianti"),
            ("45 gradi in rad", "0,7854 radianti"),
            ("1 radiante in gradi", "57,3 gradi"),
            ("π rad in gradi", "180 gradi"),
            ("2pi rad in gradi", "360 gradi"),
            ("0,5 π rad", "90 gradi"),
            ("90 gradi in giri", "0,25 giri"),
            ("100 gon in gradi", "90 gradi"),
            ("1 grado in arcmin", "60 primi d'arco"),
            ("90 degrees to radians", "1,57 radianti"),
        ] {
            assert_eq!(result(text).as_deref(), Some(expected), "{text}");
        }
        // Alone, "gradi" is still a temperature.
        assert_eq!(result("20 gradi").as_deref(), Some("68 gradi Fahrenheit"));
        assert_eq!(result("pi"), None);
    }

    #[test]
    fn angles_in_other_languages() {
        for (lang, text, expected) in [
            (Lang::De, "90 grad in radiant", "1,57 Radiant"),
            (Lang::Fr, "90 degrés en radians", "1,57 radian"),
            (Lang::Es, "180 grados en radianes", "3,14 radianes"),
            (Lang::Pl, "90 stopni na radiany", "1,57 rad"),
            (Lang::Bg, "90 градуса в радиана", "1,57 rad"),
            (Lang::El, "90 βαθμούς σε ακτίνια", "1,57 rad"),
        ] {
            let _guard = scoped(lang);
            assert_eq!(result(text).as_deref(), Some(expected), "{lang:?} {text}");
        }
    }

    #[test]
    fn other_languages() {
        let _en = scoped(Lang::En);
        assert_eq!(result("7km").as_deref(), Some("4.35 miles"));
        assert_eq!(result("7 km to yards").as_deref(), Some("7,655.29 yards"));
        assert_eq!(result("10 euro").as_deref(), Some("11.20 US dollars"));
        assert_eq!(result("1 kg a g"), None, "Italian connector");
        let _de = scoped(Lang::De);
        assert_eq!(result("7km").as_deref(), Some("4,35 Meilen"));
        assert_eq!(result("1,609344 km").as_deref(), Some("1 Meile"));
        assert_eq!(result("7 km nach m").as_deref(), Some("7.000 Meter"));
        assert_eq!(result("7 km to m").as_deref(), Some("7.000 Meter"));
        assert_eq!(result("7 Meilen").as_deref(), Some("11,27 Kilometer"));
        assert_eq!(
            result("10 Kilometer in Meilen").as_deref(),
            Some("6,21 Meilen")
        );
        assert_eq!(result("100 °F").as_deref(), Some("37,78 Grad Celsius"));
        assert_eq!(result("10 euro").as_deref(), Some("11,20 US-Dollar"));
        assert_eq!(result("10 Schweizer Franken").as_deref(), Some("9,20 Euro"));
        let c = converter().convert("7 usd").unwrap();
        assert!(c.note.unwrap().starts_with("Wechselkurse vom 11.12.2026"));
        let _fr = scoped(Lang::Fr);
        assert_eq!(result("7 km en m").as_deref(), Some("7\u{202f}000 mètres"));
        assert_eq!(
            result("1,5 km en m").as_deref(),
            Some("1\u{202f}500 mètres")
        );
        assert_eq!(result("2,4 km en mi").as_deref(), Some("1,49 mile"));
        let _es = scoped(Lang::Es);
        assert_eq!(result("5 millas").as_deref(), Some("8,05 kilómetros"));
        let _sv = scoped(Lang::Sv);
        assert_eq!(result("7 km").as_deref(), Some("4,35 engelska mil"));
        assert_eq!(result("2 matskedar").as_deref(), Some("29,57 milliliter"));
        // Languages without names yet keep the symbols, but spoons can be typed.
        let _pl2 = scoped(Lang::Pl);
        assert_eq!(result("2 łyżki").as_deref(), Some("29,57 ml"));
        let _pl = scoped(Lang::Pl);
        assert_eq!(result("7km").as_deref(), Some("4,35 mi"));
        assert_eq!(result("10 euro").as_deref(), Some("11,20 USD"));
    }
}
