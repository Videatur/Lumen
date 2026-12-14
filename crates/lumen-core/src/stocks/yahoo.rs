//! The keyless Yahoo Finance endpoints that Yahoo's own pages use: the
//! chart (`/v8/finance/chart`: price, day range, 52-week range, volume and
//! the intraday points) and the symbol search (`/v1/finance/search`).
//!
//! They are not a documented API and Yahoo's terms do not allow automated
//! access: personal use only, chosen by the user (see the module docs).

use std::fmt::Write as _;

use serde::Deserialize;

use super::{Quote, Session};
use crate::error::{Error, Result};
use crate::flight::Timestamp;

const HOST: &str = "https://query1.finance.yahoo.com";

/// Sent with each request: without a browser's user agent Yahoo answers
/// 429 at once.
pub(super) const HEADERS: &[(&str, &str)] = &[
    (
        "User-Agent",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36",
    ),
    ("Accept", "application/json"),
];

/// Opened while a symbol is being typed (see [`crate::platform::warm_up`]).
pub(super) const HOME: &str = "https://query1.finance.yahoo.com/";

/// The page shown by "See more" and Enter.
pub fn quote_page(symbol: &str) -> String {
    format!("https://finance.yahoo.com/quote/{}", encode(symbol))
}

/// Yahoo's symbol lookup for a name ("Ricerca" before a match is known).
pub fn lookup_page(name: &str) -> String {
    format!("https://finance.yahoo.com/lookup?s={}", encode(name))
}

/// Today's session in 5-minute points.
pub(super) fn intraday_url(symbol: &str) -> String {
    format!(
        "{HOST}/v8/finance/chart/{}?range=1d&interval=5m&includePrePost=false",
        encode(symbol)
    )
}

/// Three months of daily bars, for the average volume.
pub(super) fn daily_url(symbol: &str) -> String {
    format!(
        "{HOST}/v8/finance/chart/{}?range=3mo&interval=1d",
        encode(symbol)
    )
}

pub(super) fn search_url(name: &str) -> String {
    format!(
        "{HOST}/v1/finance/search?q={}&quotesCount=8&newsCount=0&listsCount=0",
        encode(name)
    )
}

/// Percent-encodes everything but unreserved characters.
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[derive(Deserialize)]
struct ChartResponse {
    chart: Chart,
}

#[derive(Deserialize)]
struct Chart {
    result: Option<Vec<ChartResult>>,
}

#[derive(Deserialize)]
struct ChartResult {
    meta: Meta,
    #[serde(default)]
    timestamp: Vec<i64>,
    indicators: Indicators,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    symbol: String,
    currency: Option<String>,
    full_exchange_name: Option<String>,
    long_name: Option<String>,
    short_name: Option<String>,
    regular_market_price: Option<f64>,
    regular_market_day_high: Option<f64>,
    regular_market_day_low: Option<f64>,
    regular_market_volume: Option<f64>,
    regular_market_time: Option<i64>,
    fifty_two_week_high: Option<f64>,
    fifty_two_week_low: Option<f64>,
    previous_close: Option<f64>,
    chart_previous_close: Option<f64>,
    price_hint: Option<u8>,
    #[serde(default)]
    gmtoffset: i64,
    current_trading_period: Option<TradingPeriods>,
    /// The session the points belong to (the last one, when closed).
    #[serde(default)]
    trading_periods: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct TradingPeriods {
    regular: Option<Period>,
}

#[derive(Deserialize, Clone, Copy)]
struct Period {
    start: i64,
    end: i64,
}

#[derive(Deserialize)]
struct Indicators {
    #[serde(default)]
    quote: Vec<Bars>,
}

#[derive(Deserialize, Default)]
struct Bars {
    #[serde(default)]
    open: Vec<Option<f64>>,
    #[serde(default)]
    close: Vec<Option<f64>>,
    #[serde(default)]
    volume: Vec<Option<f64>>,
}

fn chart(body: &[u8]) -> Result<Option<ChartResult>> {
    let response: ChartResponse = serde_json::from_slice(body)
        .map_err(|err| Error::Platform(format!("unexpected Yahoo Finance data: {err}")))?;
    Ok(response.chart.result.and_then(|r| r.into_iter().next()))
}

/// The quote and today's points from an [`intraday_url`] answer; `None`
/// when Yahoo has no such symbol.
pub(super) fn parse_intraday(body: &[u8]) -> Result<Option<Quote>> {
    let Some(result) = chart(body)? else {
        return Ok(None);
    };
    let meta = result.meta;
    let Some(price) = meta.regular_market_price else {
        return Ok(None);
    };
    let bars = result
        .indicators
        .quote
        .into_iter()
        .next()
        .unwrap_or_default();
    let mut points = Vec::new();
    let mut volumes = Vec::new();
    for (i, &t) in result.timestamp.iter().enumerate() {
        if let Some(Some(close)) = bars.close.get(i) {
            points.push((t, *close));
        }
        if let Some(Some(volume)) = bars.volume.get(i) {
            volumes.push((t, *volume));
        }
    }
    let open = bars.open.iter().flatten().next().copied();
    // The session of the points: `tradingPeriods` is [[{start, end}]].
    let shown = meta
        .trading_periods
        .as_ref()
        .and_then(|v| v.get(0)?.get(0).cloned())
        .and_then(|v| serde_json::from_value::<Period>(v).ok());
    let current = meta
        .current_trading_period
        .and_then(|p| p.regular)
        .map(|p| Session {
            start: ts(p.start),
            end: ts(p.end),
        });
    let first = points.first().map(|p| p.0);
    let last = points.last().map(|p| p.0);
    let session = shown
        .map(|p| Session {
            start: ts(p.start),
            end: ts(p.end),
        })
        .or(current)
        .or_else(|| {
            Some(Session {
                start: ts(first?),
                end: ts(last?),
            })
        });
    let previous_close = meta.previous_close.or(meta.chart_previous_close);
    Ok(Some(Quote {
        name: meta
            .long_name
            .or(meta.short_name)
            .unwrap_or_else(|| meta.symbol.clone()),
        symbol: meta.symbol,
        exchange: meta.full_exchange_name.unwrap_or_default(),
        currency: meta.currency.unwrap_or_default(),
        price,
        previous_close,
        open,
        high: meta.regular_market_day_high,
        low: meta.regular_market_day_low,
        volume: meta.regular_market_volume,
        high_52w: meta.fifty_two_week_high,
        low_52w: meta.fifty_two_week_low,
        avg_volume: None,
        pe: None,
        decimals: meta.price_hint.unwrap_or(2).min(6),
        utc_offset_secs: meta.gmtoffset,
        market_time: meta.regular_market_time.map(ts),
        trading: current,
        session,
        points,
        volumes,
    }))
}

/// The average daily volume from a [`daily_url`] answer.
pub(super) fn parse_average_volume(body: &[u8]) -> Result<Option<f64>> {
    let Some(result) = chart(body)? else {
        return Ok(None);
    };
    let volumes: Vec<f64> = result
        .indicators
        .quote
        .into_iter()
        .next()
        .unwrap_or_default()
        .volume
        .into_iter()
        .flatten()
        .filter(|v| *v > 0.0)
        .collect();
    if volumes.is_empty() {
        return Ok(None);
    }
    #[allow(clippy::cast_precision_loss, reason = "a few dozen days")]
    Ok(Some(volumes.iter().sum::<f64>() / volumes.len() as f64))
}

fn ts(secs: i64) -> Timestamp {
    Timestamp::from_second(secs).unwrap_or(Timestamp::UNIX_EPOCH)
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(default)]
    quotes: Vec<Found>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    symbol: Option<String>,
    quote_type: Option<String>,
}

/// The symbol a [`search_url`] answer finds for a name: the first stock,
/// fund, index or coin, or one of the next two when it trades on an
/// exchange of `home` (Yahoo suffixes, such as `MI` for Italian users), so
/// that `azioni eni` gives `ENI.MI` rather than the New York shares.
pub(super) fn parse_search(body: &[u8], home: &[&str]) -> Result<Option<String>> {
    let response: SearchResponse = serde_json::from_slice(body)
        .map_err(|err| Error::Platform(format!("unexpected Yahoo Finance search: {err}")))?;
    let wanted: Vec<String> = response
        .quotes
        .into_iter()
        .filter(|q| {
            matches!(
                q.quote_type.as_deref(),
                Some("EQUITY" | "ETF" | "INDEX" | "MUTUALFUND" | "CRYPTOCURRENCY")
            )
        })
        .filter_map(|q| q.symbol)
        .collect();
    let local = wanted.iter().take(3).find(|s| {
        s.rsplit_once('.')
            .is_some_and(|(_, suffix)| home.contains(&suffix))
    });
    Ok(local.or(wanted.first()).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const AAPL: &[u8] = include_bytes!("testdata/chart_aapl_1d.json");
    const AAPL_3MO: &[u8] = include_bytes!("testdata/chart_aapl_3mo.json");
    const ENI: &[u8] = include_bytes!("testdata/chart_eni_1d.json");
    const UNKNOWN: &[u8] = include_bytes!("testdata/chart_unknown.json");
    const SEARCH_APPLE: &[u8] = include_bytes!("testdata/search_apple.json");
    const SEARCH_ENI: &[u8] = include_bytes!("testdata/search_eni.json");

    #[test]
    fn intraday() {
        let q = parse_intraday(AAPL).unwrap().unwrap();
        assert_eq!(q.symbol, "AAPL");
        assert_eq!(q.name, "Apple Inc.");
        assert_eq!(q.exchange, "NasdaqGS");
        assert_eq!(q.currency, "USD");
        assert!((q.price - 338.65).abs() < 1e-9);
        assert_eq!(q.previous_close, Some(341.43));
        assert_eq!(q.open, Some(341.5));
        assert_eq!(q.high_52w, Some(360.83));
        assert_eq!(q.decimals, 2);
        assert_eq!(q.utc_offset_secs, -18_000);
        assert_eq!(q.points.len(), 79);
        let session = q.session.unwrap();
        assert_eq!(session.start.as_second(), 1_796_999_400);
        assert_eq!(session.end.as_second(), 1_797_022_800);
        let (change, percent) = q.change().unwrap();
        assert!((change + 2.78).abs() < 1e-9);
        assert!((percent + 0.814).abs() < 0.001);
    }

    #[test]
    fn closed_market_keeps_the_last_session() {
        let q = parse_intraday(ENI).unwrap().unwrap();
        assert_eq!(q.symbol, "ENI.MI");
        assert_eq!(q.name, "Eni S.p.A.");
        assert_eq!(q.currency, "EUR");
        // The points are Friday's; the next session starts on Monday.
        assert_eq!(q.session.unwrap().start.as_second(), 1_796_976_000);
        assert_eq!(q.trading.unwrap().start.as_second(), 1_797_235_200);
        assert!(!q.is_trading(Timestamp::from_second(1_797_100_000).unwrap()));
        assert!(q.is_trading(Timestamp::from_second(1_797_240_000).unwrap()));
    }

    #[test]
    fn unknown_symbol() {
        assert_eq!(parse_intraday(UNKNOWN).unwrap(), None);
        assert!(parse_intraday(b"<html>").is_err());
    }

    #[test]
    fn average_volume() {
        let avg = parse_average_volume(AAPL_3MO).unwrap().unwrap();
        assert!(avg > 10e6 && avg < 200e6, "{avg}");
    }

    #[test]
    fn search() {
        assert_eq!(
            parse_search(SEARCH_APPLE, &["MI"]).unwrap().as_deref(),
            Some("AAPL")
        );
        assert_eq!(
            parse_search(SEARCH_ENI, &["MI"]).unwrap().as_deref(),
            Some("ENI.MI")
        );
        assert_eq!(parse_search(SEARCH_ENI, &[]).unwrap().as_deref(), Some("E"));
        assert_eq!(parse_search(br#"{"quotes":[]}"#, &[]).unwrap(), None);
    }

    #[test]
    fn urls() {
        assert_eq!(
            intraday_url("ENI.MI"),
            "https://query1.finance.yahoo.com/v8/finance/chart/ENI.MI?range=1d&interval=5m&includePrePost=false"
        );
        assert!(search_url("coca cola").contains("q=coca%20cola&"));
        assert_eq!(
            quote_page("^GSPC"),
            "https://finance.yahoo.com/quote/%5EGSPC"
        );
    }
}
