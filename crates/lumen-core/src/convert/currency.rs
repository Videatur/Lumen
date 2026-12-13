//! Currencies: names, aliases, exchange rates and their on-disk cache.
//!
//! Rates come from the free Frankfurter API (European Central Bank and
//! other central banks, no key needed). They are cached in
//! `%LOCALAPPDATA%\Lumen\rates.json` so conversions keep working
//! offline with the last known rates.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::i18n::{self, Lang};
use crate::platform::HttpClient;

/// Rates are re-downloaded when the cache is older than this.
pub const MAX_RATE_AGE: Duration = Duration::from_hours(6);

/// Tried in order. v2 has ~200 currencies; v1 (ECB only, ~30 currencies)
/// is kept as a fallback because its format is stable and documented.
const SOURCES: [&str; 2] = [
    "https://api.frankfurter.dev/v2/rates?base=EUR",
    "https://api.frankfurter.dev/v1/latest?base=EUR",
];

/// Exchange rates against `base` (1 `base` = `rates[code]` `code`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rates {
    pub base: String,
    /// Reference date of the rates, `YYYY-MM-DD`.
    pub date: String,
    /// When they were downloaded, in seconds since the Unix epoch.
    pub fetched_at: u64,
    pub rates: HashMap<String, f64>,
}

impl Rates {
    /// Converts `amount` from `from` to `to` (ISO codes).
    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        let rate = |code: &str| {
            if code == self.base {
                Some(1.0)
            } else {
                self.rates.get(code).copied().filter(|r| *r > 0.0)
            }
        };
        Some(amount / rate(from)? * rate(to)?)
    }

    /// Whether `code` can be converted (the base or a currency with a rate).
    pub fn has(&self, code: &str) -> bool {
        code == self.base || self.rates.contains_key(code)
    }

    /// How long ago the rates were downloaded.
    pub fn age(&self) -> Duration {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Duration::from_secs(now.saturating_sub(self.fetched_at))
    }

    /// The rates' date in the active short date format (`11/12/2026`
    /// from `2026-12-11` in Italian).
    pub fn display_date(&self) -> String {
        let mut parts = self.date.split('-');
        let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else {
            return self.date.clone();
        };
        match (y.parse(), m.parse(), d.parse()) {
            (Ok(y), Ok(m), Ok(d)) => i18n::format_date(y, m, d),
            _ => self.date.clone(),
        }
    }

    /// Parses a Frankfurter answer: the v1 object
    /// (`{"base":"EUR","date":"…","rates":{"USD":1.05,…}}`) or the v2 list
    /// of rows (`[{"date":"…","base":"EUR","quote":"USD","rate":1.05},…]`).
    pub fn parse_api(body: &[u8], fetched_at: u64) -> Result<Self> {
        let invalid =
            |what: &str| Error::Platform(format!("unexpected exchange-rate data: {what}"));
        let value: serde_json::Value =
            serde_json::from_slice(body).map_err(|e| invalid(&e.to_string()))?;
        let text = |v: &serde_json::Value, key: &str| {
            v.get(key).and_then(|s| s.as_str()).map(str::to_owned)
        };
        let (base, date, rates) = if let Some(rows) = value.as_array() {
            let first = rows.first().ok_or_else(|| invalid("empty list"))?;
            let rates = rows
                .iter()
                .filter_map(|row| Some((text(row, "quote")?, row.get("rate")?.as_f64()?)))
                .collect();
            (text(first, "base"), text(first, "date"), rates)
        } else {
            let rates = value
                .get("rates")
                .and_then(|r| r.as_object())
                .ok_or_else(|| invalid("no rates"))?
                .iter()
                .filter_map(|(code, rate)| Some((code.clone(), rate.as_f64()?)))
                .collect();
            (text(&value, "base"), text(&value, "date"), rates)
        };
        let rates: HashMap<String, f64> = rates;
        let base = base.ok_or_else(|| invalid("no base"))?;
        if rates.is_empty() {
            return Err(invalid("no rates"));
        }
        Ok(Self {
            base,
            date: date.unwrap_or_default(),
            fetched_at,
            rates,
        })
    }

    /// Downloads the latest rates, trying each source in turn.
    pub fn download(http: &dyn HttpClient) -> Result<Self> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut last_error = Error::Platform("no exchange-rate source".into());
        for url in SOURCES {
            match http.get(url).and_then(|body| Self::parse_api(&body, now)) {
                Ok(rates) => {
                    log::info!(
                        "exchange rates: {} currencies of {} from {url}",
                        rates.rates.len(),
                        rates.date
                    );
                    return Ok(rates);
                }
                Err(err) => {
                    log::warn!("exchange rates from {url}: {err}");
                    last_error = err;
                }
            }
        }
        Err(last_error)
    }

    /// Reads rates cached by [`Self::save`].
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read(path).map_err(|e| Error::io(path, e))?;
        serde_json::from_slice(&text)
            .map_err(|e| Error::Platform(format!("invalid {}: {e}", path.display())))
    }

    /// Caches the rates on disk, for offline use at the next start.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let text = serde_json::to_vec(self).expect("rates always serialize");
        std::fs::write(path, text).map_err(|e| Error::io(path, e))
    }
}

/// The current rates, shared by the converter and the refresher.
#[derive(Debug, Clone, Default)]
pub struct RatesStore(Arc<RwLock<Option<Arc<Rates>>>>);

impl RatesStore {
    /// The current rates, if any were loaded or downloaded.
    pub fn get(&self) -> Option<Arc<Rates>> {
        self.0.read().ok()?.clone()
    }

    /// Replaces the rates; every clone of the store sees the new ones.
    pub fn set(&self, rates: Rates) {
        if let Ok(mut slot) = self.0.write() {
            *slot = Some(Arc::new(rates));
        }
    }

    /// No rates, or rates older than [`MAX_RATE_AGE`].
    pub fn is_stale(&self) -> bool {
        self.get().is_none_or(|r| r.age() >= MAX_RATE_AGE)
    }
}

/// Italian names (singular, plural) of common currencies.
fn names(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "EUR" => ("euro", "euro"),
        "USD" => ("dollaro USA", "dollari USA"),
        "GBP" => ("sterlina britannica", "sterline britanniche"),
        "JPY" => ("yen giapponese", "yen giapponesi"),
        "CHF" => ("franco svizzero", "franchi svizzeri"),
        "CAD" => ("dollaro canadese", "dollari canadesi"),
        "AUD" => ("dollaro australiano", "dollari australiani"),
        "NZD" => ("dollaro neozelandese", "dollari neozelandesi"),
        "HKD" => ("dollaro di Hong Kong", "dollari di Hong Kong"),
        "SGD" => ("dollaro di Singapore", "dollari di Singapore"),
        "CNY" => ("yuan cinese", "yuan cinesi"),
        "INR" => ("rupia indiana", "rupie indiane"),
        "BRL" => ("real brasiliano", "real brasiliani"),
        "MXN" => ("peso messicano", "pesos messicani"),
        "KRW" => ("won sudcoreano", "won sudcoreani"),
        "SEK" => ("corona svedese", "corone svedesi"),
        "NOK" => ("corona norvegese", "corone norvegesi"),
        "DKK" => ("corona danese", "corone danesi"),
        "CZK" => ("corona ceca", "corone ceche"),
        "ISK" => ("corona islandese", "corone islandesi"),
        "PLN" => ("złoty polacco", "złoty polacchi"),
        "HUF" => ("fiorino ungherese", "fiorini ungheresi"),
        "RON" => ("leu rumeno", "lei rumeni"),
        "BGN" => ("lev bulgaro", "leva bulgari"),
        "TRY" => ("lira turca", "lire turche"),
        "RUB" => ("rublo russo", "rubli russi"),
        "ZAR" => ("rand sudafricano", "rand sudafricani"),
        "ILS" => ("shekel israeliano", "shekel israeliani"),
        "AED" => ("dirham degli EAU", "dirham degli EAU"),
        "THB" => ("baht thailandese", "baht thailandesi"),
        _ => return None,
    })
}

/// English names (singular, plural) of common currencies.
fn english_names(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "EUR" => ("euro", "euros"),
        "USD" => ("US dollar", "US dollars"),
        "GBP" => ("British pound", "British pounds"),
        "JPY" => ("Japanese yen", "Japanese yen"),
        "CHF" => ("Swiss franc", "Swiss francs"),
        "CAD" => ("Canadian dollar", "Canadian dollars"),
        "AUD" => ("Australian dollar", "Australian dollars"),
        "NZD" => ("New Zealand dollar", "New Zealand dollars"),
        "HKD" => ("Hong Kong dollar", "Hong Kong dollars"),
        "SGD" => ("Singapore dollar", "Singapore dollars"),
        "CNY" => ("Chinese yuan", "Chinese yuan"),
        "INR" => ("Indian rupee", "Indian rupees"),
        "BRL" => ("Brazilian real", "Brazilian reais"),
        "MXN" => ("Mexican peso", "Mexican pesos"),
        "KRW" => ("South Korean won", "South Korean won"),
        "SEK" => ("Swedish krona", "Swedish kronor"),
        "NOK" => ("Norwegian krone", "Norwegian kroner"),
        "DKK" => ("Danish krone", "Danish kroner"),
        "CZK" => ("Czech koruna", "Czech korunas"),
        "ISK" => ("Icelandic króna", "Icelandic krónur"),
        "PLN" => ("Polish złoty", "Polish złotys"),
        "HUF" => ("Hungarian forint", "Hungarian forints"),
        "RON" => ("Romanian leu", "Romanian lei"),
        "BGN" => ("Bulgarian lev", "Bulgarian leva"),
        "TRY" => ("Turkish lira", "Turkish lira"),
        "RUB" => ("Russian ruble", "Russian rubles"),
        "ZAR" => ("South African rand", "South African rand"),
        "ILS" => ("Israeli shekel", "Israeli shekels"),
        "AED" => ("UAE dirham", "UAE dirhams"),
        "THB" => ("Thai baht", "Thai baht"),
        _ => return None,
    })
}

/// Display name of `amount` units of `code` in the active language
/// ("dollari USA", "US-Dollar"); the ISO code in the languages without
/// currency names yet, as CLDR's short format does.
pub fn name(code: &str, amount: f64) -> String {
    let lang = i18n::lang();
    let names = match lang {
        Lang::It => names(code),
        Lang::En => english_names(code),
        other => super::names::lookup(other, code),
    };
    match names {
        Some((one, many)) => {
            if i18n::plural_is_one(lang, amount) {
                one.to_owned()
            } else {
                many.to_owned()
            }
        }
        None => code.to_owned(),
    }
}

/// Currency symbols, accepted before or after the amount.
pub const SYMBOLS: [(&str, &str); 8] = [
    ("$", "USD"),
    ("€", "EUR"),
    ("£", "GBP"),
    ("¥", "JPY"),
    ("₹", "INR"),
    ("₩", "KRW"),
    ("₺", "TRY"),
    ("₽", "RUB"),
];

/// Codes accepted when typed in lower case (`7 usd`). Any other code the
/// rate table knows must be typed in upper case (`7 ALL`), so that words
/// like "all", "try" or "top" are not mistaken for currencies.
const COMMON_CODES: [&str; 34] = [
    "usd", "eur", "gbp", "jpy", "chf", "cad", "aud", "nzd", "hkd", "sgd", "cny", "inr", "brl",
    "mxn", "krw", "sek", "nok", "dkk", "czk", "isk", "pln", "huf", "ron", "bgn", "rub", "zar",
    "ils", "aed", "thb", "sar", "idr", "myr", "php", "twd",
];

/// Words (Italian and English) for currencies, lower case.
const WORDS: &[(&str, &str)] = &[
    ("euro", "EUR"),
    ("euros", "EUR"),
    ("dollaro", "USD"),
    ("dollari", "USD"),
    ("dollar", "USD"),
    ("dollars", "USD"),
    ("dollaro usa", "USD"),
    ("dollari usa", "USD"),
    ("dollaro americano", "USD"),
    ("dollari americani", "USD"),
    ("us dollar", "USD"),
    ("us dollars", "USD"),
    ("bucks", "USD"),
    ("sterlina", "GBP"),
    ("sterline", "GBP"),
    ("sterling", "GBP"),
    ("pound sterling", "GBP"),
    ("pounds sterling", "GBP"),
    ("british pound", "GBP"),
    ("british pounds", "GBP"),
    ("yen", "JPY"),
    ("franco svizzero", "CHF"),
    ("franchi svizzeri", "CHF"),
    ("franco", "CHF"),
    ("franchi", "CHF"),
    ("swiss franc", "CHF"),
    ("swiss francs", "CHF"),
    ("fr.", "CHF"),
    ("dollaro canadese", "CAD"),
    ("dollari canadesi", "CAD"),
    ("canadian dollar", "CAD"),
    ("canadian dollars", "CAD"),
    ("dollaro australiano", "AUD"),
    ("dollari australiani", "AUD"),
    ("australian dollar", "AUD"),
    ("australian dollars", "AUD"),
    ("yuan", "CNY"),
    ("renminbi", "CNY"),
    ("rupia", "INR"),
    ("rupie", "INR"),
    ("rupee", "INR"),
    ("rupees", "INR"),
    ("real", "BRL"),
    ("reais", "BRL"),
    ("won", "KRW"),
    ("corona svedese", "SEK"),
    ("corone svedesi", "SEK"),
    ("corona norvegese", "NOK"),
    ("corone norvegesi", "NOK"),
    ("corona danese", "DKK"),
    ("corone danesi", "DKK"),
    ("corona ceca", "CZK"),
    ("corone ceche", "CZK"),
    ("zloty", "PLN"),
    ("złoty", "PLN"),
    ("fiorino", "HUF"),
    ("fiorini", "HUF"),
    ("forint", "HUF"),
    ("lira turca", "TRY"),
    ("lire turche", "TRY"),
    ("rublo", "RUB"),
    ("rubli", "RUB"),
    ("ruble", "RUB"),
    ("rubles", "RUB"),
    ("rand", "ZAR"),
    ("peso messicano", "MXN"),
    ("pesos messicani", "MXN"),
];

/// Finds the currency typed as `raw` (trimmed, original case) and
/// `token` (normalized). Codes must be known to `rates`.
pub fn lookup(raw: &str, token: &str, rates: &Rates) -> Option<String> {
    let code = SYMBOLS
        .iter()
        .chain(WORDS)
        .find(|(alias, _)| *alias == token)
        .map(|(_, code)| (*code).to_owned())
        .or_else(|| {
            let is_code = token.len() == 3 && token.bytes().all(|b| b.is_ascii_lowercase());
            let typed_upper = raw.bytes().all(|b| b.is_ascii_uppercase());
            (is_code && (typed_upper || COMMON_CODES.contains(&token)))
                .then(|| token.to_ascii_uppercase())
        })
        .or_else(|| {
            // The full names of the active language (`10 Schweizer Franken`).
            super::names::table(i18n::lang())?
                .iter()
                .filter(|(code, _, _)| code.bytes().all(|b| b.is_ascii_uppercase()))
                .find(|(_, one, other)| {
                    i18n::is_lowercase_of(one, token) || i18n::is_lowercase_of(other, token)
                })
                .map(|(code, _, _)| (*code).to_owned())
        })?;
    rates.has(&code).then_some(code)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample() -> Rates {
        Rates {
            base: "EUR".into(),
            date: "2026-12-11".into(),
            fetched_at: 0,
            rates: [
                ("USD", 1.12),
                ("GBP", 0.88),
                ("JPY", 124.6),
                ("CHF", 1.0864),
                ("CAD", 1.4864),
                ("ALL", 98.0),
            ]
            .into_iter()
            .map(|(c, r)| (c.to_owned(), r))
            .collect(),
        }
    }

    /// Rates for every currency with a name, all 1.
    pub(crate) fn all_rates() -> Rates {
        let mut rates = sample();
        for (code, _) in WORDS {
            rates.rates.entry((*code).to_owned()).or_insert(1.0);
        }
        for code in [
            "AUD", "NZD", "HKD", "SGD", "CNY", "INR", "BRL", "MXN", "KRW", "SEK", "NOK", "DKK",
            "CZK", "ISK", "PLN", "HUF", "RON", "BGN", "TRY", "RUB", "ZAR", "ILS", "AED", "THB",
        ] {
            rates.rates.entry(code.to_owned()).or_insert(1.0);
        }
        rates
    }

    #[test]
    fn cross_rates() {
        let r = sample();
        assert!((r.convert(7.0, "USD", "EUR").unwrap() - 6.25).abs() < 1e-9);
        assert!((r.convert(1.0, "EUR", "EUR").unwrap() - 1.0).abs() < 1e-9);
        assert!((r.convert(1.12, "USD", "GBP").unwrap() - 0.88).abs() < 1e-9);
        assert_eq!(r.convert(1.0, "USD", "XYZ"), None);
    }

    #[test]
    fn parses_v1_and_v2() {
        let v1 =
            br#"{"amount":1.0,"base":"EUR","date":"2026-12-11","rates":{"USD":1.05,"JPY":160.1}}"#;
        let r = Rates::parse_api(v1, 5).unwrap();
        assert_eq!((r.base.as_str(), r.date.as_str()), ("EUR", "2026-12-11"));
        assert!((r.rates["USD"] - 1.05).abs() < 1e-12);
        assert_eq!(r.fetched_at, 5);

        let v2 = br#"[{"date":"2026-12-11","base":"EUR","quote":"USD","rate":1.05},
                      {"date":"2026-12-11","base":"EUR","quote":"GBP","rate":0.83}]"#;
        let r = Rates::parse_api(v2, 0).unwrap();
        assert_eq!(r.base, "EUR");
        assert_eq!(r.rates.len(), 2);
        assert!(Rates::parse_api(b"{}", 0).is_err());
        assert!(Rates::parse_api(b"[]", 0).is_err());
        assert!(Rates::parse_api(b"<html>", 0).is_err());
    }

    #[test]
    fn cache_round_trip() {
        let dir = std::env::temp_dir().join(format!("lumen-rates-{}", std::process::id()));
        let path = dir.join("rates.json");
        let r = sample();
        r.save(&path).unwrap();
        assert_eq!(Rates::load(&path).unwrap(), r);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn aliases() {
        let r = sample();
        assert_eq!(lookup("usd", "usd", &r).as_deref(), Some("USD"));
        assert_eq!(lookup("$", "$", &r).as_deref(), Some("USD"));
        assert_eq!(lookup("dollari", "dollari", &r).as_deref(), Some("USD"));
        assert_eq!(lookup("Euro", "euro", &r).as_deref(), Some("EUR"));
        assert_eq!(lookup("sterline", "sterline", &r).as_deref(), Some("GBP"));
        // Rare codes only in upper case.
        assert_eq!(lookup("all", "all", &r), None);
        assert_eq!(lookup("ALL", "all", &r).as_deref(), Some("ALL"));
        // Unknown to the rate table.
        assert_eq!(lookup("rubli", "rubli", &r), None);
    }

    #[test]
    fn staleness() {
        let store = RatesStore::default();
        assert!(store.is_stale());
        store.set(sample()); // fetched_at = 0: very old
        assert!(store.is_stale());
        let mut fresh = sample();
        fresh.fetched_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        store.set(fresh);
        assert!(!store.is_stale());
    }
}
