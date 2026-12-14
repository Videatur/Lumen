//! Recognizes what a stock search asks for: a symbol (`AAPL`, `ENI.MI`,
//! `stock aapl`) or a company named after a keyword (`azioni apple`).
//!
//! A symbol typed alone must be a known one (from an embedded table of
//! US-listed stocks and ETFs) or carry an exchange suffix, so that
//! ordinary searches are not taken for stocks; in lower case (`aapl`) only
//! a few well-known symbols count, and only weakly.

use std::sync::LazyLock;

use super::text::keyword_texts;

/// `SYMBOL\tName` per line, sorted by symbol; `#` starts a comment.
const SYMBOLS: &str = include_str!("symbols.tsv");

/// Exchange suffixes of Yahoo symbols (`ENI.MI`, `SAP.DE`, `7203.T`).
const EXCHANGE_SUFFIXES: &[&str] = &[
    "AS", "AT", "AX", "BD", "BR", "CO", "DE", "F", "HE", "HK", "IC", "IR", "KS", "L", "LS", "MC",
    "MI", "NS", "NZ", "OL", "PA", "PR", "RG", "SA", "SG", "SI", "SS", "ST", "SW", "SZ", "T", "TA",
    "TL", "TO", "TW", "V", "VI", "VS", "WA", "BO", "MU", "DU", "HM", "BE",
];

/// Symbols also recognized in lower case (`aapl`): well known, and not
/// ordinary words.
const WELL_KNOWN: &[&str] = &[
    "AAPL", "ABBV", "ABNB", "ABT", "ADBE", "AMAT", "AMD", "AMGN", "AMZN", "ARKK", "ARM", "ASML",
    "AVGO", "AXP", "BABA", "BAC", "BHP", "BLK", "BMY", "BNTX", "BRK-B", "BUD", "BX", "COIN",
    "COST", "CRM", "CRWD", "CSCO", "CSX", "CVS", "CVX", "DDOG", "DELL", "DHR", "DIA", "DIS", "ELV",
    "GILD", "GLD", "GOOG", "GOOGL", "GS", "HD", "HON", "HOOD", "HPQ", "IBM", "INTC", "ISRG", "IWM",
    "JNJ", "JPM", "KKR", "KLAC", "KO", "LCID", "LLY", "LMT", "LRCX", "MCD", "MDLZ", "MCO", "META",
    "MMM", "MRK", "MRNA", "MSFT", "MSTR", "MU", "NFLX", "NIO", "NKE", "NVDA", "NVO", "ORCL",
    "PANW", "PFE", "PLTR", "PYPL", "QCOM", "QQQ", "RBLX", "RDDT", "REGN", "RIVN", "RTX", "SBUX",
    "SCHW", "SHEL", "SHOP", "SLV", "SMCI", "SNOW", "SONY", "SPGI", "SPOT", "SPY", "STLA", "SYK",
    "TLT", "TMO", "TMUS", "TSLA", "TSM", "TTD", "TTWO", "TXN", "UBER", "UNH", "UNP", "UPS", "USO",
    "VOO", "VRTX", "VTI", "VZ", "WFC", "WMT", "XOM", "ZM",
];

/// The table, sorted by symbol (binary search).
static TABLE: LazyLock<Vec<(&'static str, &'static str)>> = LazyLock::new(|| {
    let mut rows: Vec<_> = SYMBOLS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .collect();
    rows.sort_unstable_by_key(|(symbol, _)| *symbol);
    rows
});

/// The company of a US-listed `symbol` ("AAPL" -> "Apple Inc."), if known.
pub fn company(symbol: &str) -> Option<&'static str> {
    let table = &*TABLE;
    table
        .binary_search_by_key(&symbol, |(s, _)| *s)
        .ok()
        .map(|i| table[i].1)
}

/// What a stock search asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A Yahoo symbol, upper case ("AAPL", "BRK-B", "ENI.MI").
    Symbol(String),
    /// A company to look up by name ("apple").
    Name(String),
}

/// A recognized stock search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockQuery {
    pub target: Target,
    /// The user asked explicitly: with a keyword (`azioni apple`) or with
    /// the symbol in capitals (`AAPL`). Other matches (`aapl`) are only
    /// looked up once their row is selected.
    pub explicit: bool,
}

impl StockQuery {
    /// The cache key: the symbol, or `?name` for a name to look up.
    pub fn key(&self) -> String {
        match &self.target {
            Target::Symbol(symbol) => symbol.clone(),
            Target::Name(name) => format!("?{}", name.to_lowercase()),
        }
    }

    /// What to show before the quote is known: "AAPL · Apple Inc.", "apple".
    pub fn label(&self) -> String {
        match &self.target {
            Target::Symbol(symbol) => match company(symbol) {
                Some(name) => format!("{symbol} · {name}"),
                None => symbol.clone(),
            },
            Target::Name(name) => name.clone(),
        }
    }
}

/// The stock asked for by `raw`, if any.
pub fn parse_query(raw: &str) -> Option<StockQuery> {
    let text = raw.trim();
    for t in keyword_texts() {
        for keyword in t.prefixes {
            let rest = strip_prefix(text, keyword).or_else(|| strip_suffix(text, keyword));
            if let Some(rest) = rest.map(str::trim).filter(|r| r.chars().count() >= 2) {
                let target = symbol(rest, true)
                    .map_or_else(|| Target::Name(rest.to_owned()), Target::Symbol);
                return Some(StockQuery {
                    target,
                    explicit: true,
                });
            }
        }
    }
    if let Some(symbol) = symbol(text, false) {
        return Some(StockQuery {
            target: Target::Symbol(symbol),
            explicit: true,
        });
    }
    let upper = text.to_ascii_uppercase().replace('.', "-");
    WELL_KNOWN.contains(&upper.as_str()).then_some(StockQuery {
        target: Target::Symbol(upper),
        explicit: false,
    })
}

/// `text` without the leading `keyword` (any case) and a space.
fn strip_prefix<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let head = text.get(..keyword.len())?;
    let rest = &text[keyword.len()..];
    (head.eq_ignore_ascii_case(keyword) || head.to_lowercase() == keyword)
        .then_some(rest)
        .filter(|r| r.starts_with(char::is_whitespace))
}

/// `text` without a space and the trailing `keyword` (any case).
fn strip_suffix<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let split = text.len().checked_sub(keyword.len())?;
    let tail = text.get(split..)?;
    let rest = &text[..split];
    (tail.eq_ignore_ascii_case(keyword) || tail.to_lowercase() == keyword)
        .then_some(rest)
        .filter(|r| r.ends_with(char::is_whitespace))
}

/// The symbol written by `text`: a known US one (`AAPL`, `BRK.B`), or one
/// with an exchange suffix (`ENI.MI`). Without a keyword it must be typed
/// in capitals and have two characters at least, so that typing `Word`
/// never shows `W`.
fn symbol(text: &str, after_keyword: bool) -> Option<String> {
    if text.len() > 12 || !text.is_ascii() || text.contains(char::is_whitespace) {
        return None;
    }
    if !after_keyword && (text.len() < 2 || text.bytes().any(|b| b.is_ascii_lowercase())) {
        return None;
    }
    let upper = text.to_ascii_uppercase();
    // A share class: BRK.B or BRK-B.
    let class = upper.replace('.', "-");
    if company(&class).is_some() {
        return Some(class);
    }
    let (base, suffix) = upper.rsplit_once('.')?;
    let valid_base = (1..=6).contains(&base.len())
        && base.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    (valid_base && EXCHANGE_SUFFIXES.contains(&suffix)).then_some(upper)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn sym(s: &str, explicit: bool) -> StockQuery {
        StockQuery {
            target: Target::Symbol(s.to_owned()),
            explicit,
        }
    }

    #[test]
    fn table() {
        assert_eq!(company("AAPL"), Some("Apple Inc."));
        assert_eq!(company("BRK-B"), Some("Berkshire Hathaway Inc."));
        assert_eq!(company("ZZZZZZ"), None);
        for s in WELL_KNOWN {
            assert!(company(s).is_some(), "{s}");
        }
    }

    #[test]
    fn symbols() {
        let _it = scoped(Lang::It);
        assert_eq!(parse_query("AAPL"), Some(sym("AAPL", true)));
        assert_eq!(parse_query("aapl"), Some(sym("AAPL", false)));
        assert_eq!(parse_query("BRK.B"), Some(sym("BRK-B", true)));
        assert_eq!(parse_query("ENI.MI"), Some(sym("ENI.MI", true)));
        assert_eq!(parse_query("7203.T"), Some(sym("7203.T", true)));
        // Ordinary searches.
        assert_eq!(parse_query("eni.mi"), None);
        assert_eq!(parse_query("bild.de"), None);
        assert_eq!(parse_query("Word"), None);
        assert_eq!(parse_query("W"), None);
        assert_eq!(parse_query("PDF"), None);
        assert_eq!(parse_query("notepad"), None);
        assert_eq!(parse_query("now"), None);
    }

    #[test]
    fn keywords() {
        let _it = scoped(Lang::It);
        assert_eq!(parse_query("azioni aapl"), Some(sym("AAPL", true)));
        assert_eq!(parse_query("stock eni.mi"), Some(sym("ENI.MI", true)));
        assert_eq!(parse_query("aapl azioni"), Some(sym("AAPL", true)));
        assert_eq!(
            parse_query("Azioni Apple"),
            Some(StockQuery {
                target: Target::Name("Apple".into()),
                explicit: true,
            })
        );
        assert_eq!(parse_query("azioni"), None);
        assert_eq!(parse_query("azioni a"), None);
        let _de = scoped(Lang::De);
        assert_eq!(parse_query("aktie sap.de"), Some(sym("SAP.DE", true)));
    }
}
