//! The price/earnings ratio from Finnhub's basic financials, with the
//! user's own free key (`[stocks] finnhub_key`; personal, non-commercial
//! use). Yahoo's chart has no P/E and its quote endpoints need a session
//! cookie, so without a key the P/E is not shown.

use serde::Deserialize;

use crate::error::{Error, Result};

/// The basic financials of a US symbol (the free plan covers US stocks).
pub(super) fn metric_url(symbol: &str) -> String {
    format!("https://finnhub.io/api/v1/stock/metric?symbol={symbol}&metric=all")
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    metric: Metric,
}

#[derive(Deserialize, Default)]
#[allow(clippy::struct_field_names, reason = "Finnhub's names")]
struct Metric {
    #[serde(rename = "peTTM")]
    pe_ttm: Option<f64>,
    #[serde(rename = "peBasicExclExtraTTM")]
    pe_basic: Option<f64>,
    #[serde(rename = "peExclExtraTTM")]
    pe_excl_extra: Option<f64>,
}

/// The trailing P/E; `None` when not known or not meaningful (losses).
pub(super) fn parse_pe(body: &[u8]) -> Result<Option<f64>> {
    let response: Response = serde_json::from_slice(body)
        .map_err(|err| Error::Platform(format!("unexpected Finnhub data: {err}")))?;
    let m = response.metric;
    Ok(m.pe_ttm
        .or(m.pe_basic)
        .or(m.pe_excl_extra)
        .filter(|pe| pe.is_finite() && *pe > 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pe() {
        let body = br#"{"metric":{"52WeekHigh":360.83,"peTTM":25.05},"symbol":"AAPL"}"#;
        assert_eq!(parse_pe(body).unwrap(), Some(25.05));
        let body = br#"{"metric":{"peBasicExclExtraTTM":-3.1},"symbol":"RIVN"}"#;
        assert_eq!(parse_pe(body).unwrap(), None);
        assert_eq!(parse_pe(br#"{"metric":{}}"#).unwrap(), None);
        assert_eq!(parse_pe(b"{}").unwrap(), None);
        assert!(parse_pe(b"nope").is_err());
    }
}
