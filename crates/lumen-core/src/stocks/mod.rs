//! Stock quotes, shown like macOS Spotlight (`AAPL`, `azioni apple`): a
//! row with the price and change, and a side panel with the day's chart,
//! range, volume, 52-week range, average volume and P/E.
//!
//! Only a known symbol, one with an exchange suffix or a company named
//! after a keyword is looked up (see [`parse_query`]); a symbol typed in
//! lower case (`aapl`) only when its row is selected. Prices come from
//! Yahoo Finance's keyless chart and search endpoints (the ones its pages
//! use; not a documented API, personal use only: chosen by the user), the
//! P/E from Finnhub with the user's own free key (`[stocks] finnhub_key`).
//! US symbols are from the Nasdaq Trader symbol directory.
//!
//! Requests are made by the UI on a background thread through
//! [`StockService::fetch`]; the synchronous provider only reads the
//! in-memory cache.

mod finnhub;
mod symbol;
mod text;
mod yahoo;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub use symbol::{StockQuery, Target, company, parse_query};
pub use text::{StockText, of, text};
pub use yahoo::{lookup_page, quote_page};

use crate::config::StocksConfig;
use crate::error::{Error, Result};
use crate::flight::Timestamp;
use crate::i18n::{self, Lang};
use crate::platform::HttpClient;

/// Stable id of the stock row.
pub const STOCK_ID: &str = "stock";

/// A quote whose market is trading is downloaded again after this.
const TRADING_MAX_AGE: Duration = Duration::from_mins(1);
/// The market is closed: the price does not move.
const CLOSED_MAX_AGE: Duration = Duration::from_mins(15);
const NOT_FOUND_MAX_AGE: Duration = Duration::from_mins(30);
/// After a failed download (offline), wait this long before retrying.
const RETRY_AFTER: Duration = Duration::from_mins(1);
/// The average volume and the P/E barely move during a day.
const EXTRAS_MAX_AGE: Duration = Duration::from_hours(6);
const MAX_CACHED: usize = 64;

/// A trading session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    pub start: Timestamp,
    pub end: Timestamp,
}

/// Everything the stock row and panel show.
#[derive(Debug, Clone, PartialEq)]
pub struct Quote {
    /// "AAPL", "ENI.MI".
    pub symbol: String,
    /// "Apple Inc.".
    pub name: String,
    /// `NasdaqGS`, `Milan`.
    pub exchange: String,
    /// "USD".
    pub currency: String,
    /// The last price.
    pub price: f64,
    pub previous_close: Option<f64>,
    pub open: Option<f64>,
    /// The day's range.
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub volume: Option<f64>,
    pub high_52w: Option<f64>,
    pub low_52w: Option<f64>,
    /// Average daily volume of the last three months.
    pub avg_volume: Option<f64>,
    /// Trailing price/earnings ratio (with a Finnhub key).
    pub pe: Option<f64>,
    /// Decimals of the prices.
    pub decimals: u8,
    /// The exchange's offset from UTC, for the hours under the chart.
    pub utc_offset_secs: i64,
    /// When `price` was set.
    pub market_time: Option<Timestamp>,
    /// The current or next regular session.
    pub trading: Option<Session>,
    /// The session of `points` (the last one while closed).
    pub session: Option<Session>,
    /// Closing price of each 5-minute bar, oldest first.
    pub points: Vec<(i64, f64)>,
    /// Volume of each 5-minute bar.
    pub volumes: Vec<(i64, f64)>,
}

impl Quote {
    /// Change from the previous close, absolute and in percent.
    pub fn change(&self) -> Option<(f64, f64)> {
        let previous = self.previous_close.filter(|p| *p > 0.0)?;
        let change = self.price - previous;
        Some((change, change / previous * 100.0))
    }

    /// The price went up (or did not move) since the previous close.
    pub fn is_up(&self) -> bool {
        self.change().is_none_or(|(c, _)| c >= 0.0)
    }

    /// The regular session is open at `now`.
    pub fn is_trading(&self, now: Timestamp) -> bool {
        self.trading.is_some_and(|s| s.start <= now && now < s.end)
    }

    /// A price with the quote's decimals: "338,65".
    pub fn format_price(&self, x: f64) -> String {
        i18n::format_fixed(x, usize::from(self.decimals))
    }

    /// "+2,04 (0,64%)", "-2,78 (-0,81%)".
    pub fn format_change(&self) -> Option<String> {
        let (change, percent) = self.change()?;
        let sign = if change > 0.0 { "+" } else { "" };
        Some(format!(
            "{sign}{} ({sign}{}%)",
            self.format_price(change),
            i18n::format_fixed(percent, 2)
        ))
    }

    /// "338,65 USD · -2,78 (-0,81%)": the row's subtitle.
    pub fn summary(&self) -> String {
        let price = format!("{} {}", self.format_price(self.price), self.currency);
        match self.format_change() {
            Some(change) => format!("{} · {change}", price.trim_end()),
            None => price.trim_end().to_owned(),
        }
    }
}

/// "20,45M", "1,23B", "950,2K", "812".
pub fn format_volume(x: f64) -> String {
    let (value, unit) = if x >= 1e9 {
        (x / 1e9, "B")
    } else if x >= 1e6 {
        (x / 1e6, "M")
    } else if x >= 1e4 {
        (x / 1e3, "K")
    } else {
        return i18n::format_fixed(x, 0);
    };
    format!("{}{unit}", i18n::format_fixed(value, 2))
}

/// What is known about a stock search.
#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    /// Being downloaded (or never asked for).
    Pending,
    Ready(Arc<Quote>),
    NotFound,
    Failed(String),
}

#[derive(Debug, Clone)]
enum Entry {
    Ready(Arc<Quote>),
    NotFound,
    Failed(String),
}

#[derive(Debug, Clone, Copy, Default)]
struct Extras {
    avg_volume: Option<f64>,
    pe: Option<f64>,
}

type Cache<T> = Arc<Mutex<HashMap<String, (Instant, T)>>>;

/// In-memory cache of quotes by search ([`StockQuery::key`]), shared by
/// the provider and the UI. Cloning is cheap.
#[derive(Debug, Clone, Default)]
pub struct StockService {
    quotes: Cache<Entry>,
    /// Average volume and P/E by symbol.
    extras: Cache<Extras>,
}

impl StockService {
    /// The cached state of `query`, and whether it must be (re)downloaded.
    pub fn lookup(&self, query: &StockQuery) -> (Lookup, bool) {
        let cache = self.quotes.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((at, entry)) = cache.get(&query.key()) else {
            return (Lookup::Pending, true);
        };
        let age = at.elapsed();
        match entry {
            Entry::Ready(quote) => {
                let max_age = if quote.is_trading(Timestamp::now()) {
                    TRADING_MAX_AGE
                } else {
                    CLOSED_MAX_AGE
                };
                (Lookup::Ready(quote.clone()), age >= max_age)
            }
            Entry::NotFound => (Lookup::NotFound, age >= NOT_FOUND_MAX_AGE),
            Entry::Failed(error) => (Lookup::Failed(error.clone()), age >= RETRY_AFTER),
        }
    }

    /// Opens the connection to Yahoo while a symbol is being typed (see
    /// [`crate::platform::warm_up`]). Blocks: call it on a background
    /// thread.
    pub fn warm_up(&self, http: &dyn HttpClient) {
        crate::platform::warm_up(http, yahoo::HOME, yahoo::HEADERS);
    }

    /// Downloads the quote asked for by `query` and caches the outcome.
    /// Blocks: call it on a background thread.
    pub fn fetch(
        &self,
        http: &dyn HttpClient,
        config: &StocksConfig,
        query: &StockQuery,
    ) -> Lookup {
        let key = query.key();
        let entry = match self.find(http, config, query) {
            Ok(Some(quote)) => {
                log::info!("stock {key}: {} {}", quote.symbol, quote.price);
                Entry::Ready(Arc::new(quote))
            }
            Ok(None) => Entry::NotFound,
            Err(err) => {
                log::warn!("stock {key}: {err}");
                Entry::Failed(err.to_string())
            }
        };
        let mut cache = self.quotes.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= MAX_CACHED {
            cache.clear();
        }
        // Keep the last quote rather than replace it with a failure; ask
        // again after `RETRY_AFTER`.
        let keep_stale = matches!(entry, Entry::Failed(_))
            && matches!(cache.get(&key), Some((_, Entry::Ready(_))));
        if keep_stale {
            if let Some((at, _)) = cache.get_mut(&key) {
                *at = Instant::now()
                    .checked_sub(CLOSED_MAX_AGE.saturating_sub(RETRY_AFTER))
                    .unwrap_or(*at);
            }
        } else {
            cache.insert(key, (Instant::now(), entry));
        }
        drop(cache);
        self.lookup(query).0
    }

    fn find(
        &self,
        http: &dyn HttpClient,
        config: &StocksConfig,
        query: &StockQuery,
    ) -> Result<Option<Quote>> {
        let symbol = match &query.target {
            Target::Symbol(symbol) => symbol.clone(),
            Target::Name(name) => {
                let body = http.get_with_headers(&yahoo::search_url(name), yahoo::HEADERS)?;
                match yahoo::parse_search(&body, home_exchanges(i18n::lang()))? {
                    Some(symbol) => symbol,
                    None => return Ok(None),
                }
            }
        };
        let body = match http.get_with_headers(&yahoo::intraday_url(&symbol), yahoo::HEADERS) {
            Ok(body) => body,
            Err(err) if is_not_found(&err) => return Ok(None),
            Err(err) => return Err(err),
        };
        let Some(mut quote) = yahoo::parse_intraday(&body)? else {
            return Ok(None);
        };
        let extras = self.extras(http, config, &quote.symbol);
        quote.avg_volume = extras.avg_volume;
        quote.pe = extras.pe;
        Ok(Some(quote))
    }

    /// The average volume and P/E of `symbol`, cached for hours. Failures
    /// only leave them out.
    fn extras(&self, http: &dyn HttpClient, config: &StocksConfig, symbol: &str) -> Extras {
        {
            let cache = self.extras.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((at, extras)) = cache.get(symbol)
                && at.elapsed() < EXTRAS_MAX_AGE
            {
                return *extras;
            }
        }
        let avg_volume = http
            .get_with_headers(&yahoo::daily_url(symbol), yahoo::HEADERS)
            .and_then(|body| yahoo::parse_average_volume(&body))
            .inspect_err(|err| log::warn!("average volume of {symbol}: {err}"))
            .ok()
            .flatten();
        let key = config.finnhub_key.expose().trim();
        // The free plan covers US symbols only (no exchange suffix).
        let pe = (!key.is_empty() && !symbol.contains(['.', '^', '=']))
            .then(|| {
                http.get_with_headers(&finnhub::metric_url(symbol), &[("X-Finnhub-Token", key)])
                    .and_then(|body| finnhub::parse_pe(&body))
                    .inspect_err(|err| log::warn!("P/E of {symbol}: {err}"))
                    .ok()
                    .flatten()
            })
            .flatten();
        let extras = Extras { avg_volume, pe };
        let mut cache = self.extras.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= MAX_CACHED {
            cache.clear();
        }
        cache.insert(symbol.to_owned(), (Instant::now(), extras));
        extras
    }
}

fn is_not_found(err: &Error) -> bool {
    matches!(
        err,
        Error::Http {
            status: 404 | 204,
            ..
        }
    )
}

/// The Yahoo suffixes of the exchanges of the language's country, tried
/// first when a company is looked up by name.
fn home_exchanges(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::It => &["MI"],
        Lang::De => &["DE", "F"],
        Lang::Fr => &["PA"],
        Lang::Es => &["MC"],
        Lang::Nl => &["AS"],
        Lang::Pt => &["LS"],
        Lang::Sv => &["ST"],
        Lang::Da => &["CO"],
        Lang::Fi => &["HE"],
        Lang::Pl => &["WA"],
        Lang::Cs => &["PR"],
        Lang::Hu => &["BD"],
        Lang::Ga => &["IR"],
        Lang::El => &["AT"],
        Lang::Et => &["TL"],
        Lang::Lv => &["RG"],
        Lang::Lt => &["VS"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::scoped;
    use crate::platform::HttpClient;

    /// Answers from the fixtures, counting requests.
    #[derive(Default)]
    struct Fake {
        asked: Mutex<Vec<String>>,
    }

    impl HttpClient for Fake {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            self.get_with_headers(url, &[])
        }

        fn get_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>> {
            self.asked.lock().unwrap().push(url.to_owned());
            let body: &[u8] = if url.contains("/search?q=eni") {
                include_bytes!("testdata/search_eni.json")
            } else if url.contains("chart/ENI.MI?range=1d") {
                include_bytes!("testdata/chart_eni_1d.json")
            } else if url.contains("chart/AAPL?range=1d") {
                include_bytes!("testdata/chart_aapl_1d.json")
            } else if url.contains("chart/AAPL?range=3mo") {
                include_bytes!("testdata/chart_aapl_3mo.json")
            } else if url.contains("finnhub.io") {
                assert_eq!(headers, &[("X-Finnhub-Token", "k")]);
                br#"{"metric":{"peTTM":25.05}}"#
            } else {
                return Err(Error::Http {
                    status: 404,
                    url: url.to_owned(),
                });
            };
            Ok(body.to_vec())
        }
    }

    #[test]
    fn fetch_symbol_with_extras() {
        let _it = scoped(Lang::It);
        let service = StockService::default();
        let http = Fake::default();
        let config = StocksConfig {
            finnhub_key: "k".into(),
            ..StocksConfig::default()
        };
        let query = parse_query("AAPL").unwrap();
        assert_eq!(service.lookup(&query), (Lookup::Pending, true));
        let Lookup::Ready(quote) = service.fetch(&http, &config, &query) else {
            panic!("no quote");
        };
        assert_eq!(quote.pe, Some(25.05));
        assert!(quote.avg_volume.is_some());
        assert_eq!(quote.summary(), "338,65 USD · -2,78 (-0,81%)");
        assert!(!quote.is_up());
        assert_eq!(http.asked.lock().unwrap().len(), 3);
        // The extras are cached.
        service.fetch(&http, &config, &query);
        assert_eq!(http.asked.lock().unwrap().len(), 4);
    }

    #[test]
    fn fetch_by_name_prefers_home_exchange() {
        let _it = scoped(Lang::It);
        let service = StockService::default();
        let http = Fake::default();
        let query = parse_query("azioni eni").unwrap();
        let Lookup::Ready(quote) = service.fetch(&http, &StocksConfig::default(), &query) else {
            panic!("no quote");
        };
        assert_eq!(quote.symbol, "ENI.MI");
        assert_eq!(quote.pe, None);
        // No Finnhub request without a key.
        assert!(
            http.asked
                .lock()
                .unwrap()
                .iter()
                .all(|u| !u.contains("finnhub"))
        );
    }

    #[test]
    fn unknown() {
        let service = StockService::default();
        let query = parse_query("ZZZZ.MI").unwrap();
        assert_eq!(
            service.fetch(&Fake::default(), &StocksConfig::default(), &query),
            Lookup::NotFound
        );
        assert_eq!(service.lookup(&query), (Lookup::NotFound, false));
    }

    #[test]
    fn volumes() {
        let _it = scoped(Lang::It);
        assert_eq!(format_volume(20_450_000.0), "20,45M");
        assert_eq!(format_volume(1_234_000_000.0), "1,23B");
        assert_eq!(format_volume(95_000.0), "95,00K");
        assert_eq!(format_volume(812.0), "812");
    }
}
