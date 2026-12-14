//! Date filters of the file search, as in Spotlight: "file di ieri",
//! "pdf della settimana scorsa", "fattura modificata il mese scorso",
//! "files from last week".
//!
//! A query that ends (or, as in Hungarian "tegnapi fájlok", starts) with a
//! period ("ieri", "la settimana scorsa") lists only files modified in that
//! period, provided something says that files are meant: a word for files
//! or for "modified" ([`DateText::markers`]), a connector before the period
//! ("fattura **di** ieri") or a file type ("pdf"). The period alone ("oggi")
//! stays a normal search, unless <kbd>Tab</kbd> makes it a tag. Words are
//! accepted in the active language and in English, like every keyword.

mod text;

use jiff::ZonedDateTime as Zoned;
use jiff::civil::Date;

pub use text::{DateText, of, text};

use crate::file_filter::FileFilter;
use crate::i18n::{self, Lang};

/// A period of modification dates, counted in the local calendar; weeks
/// start on Monday.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Period {
    Today,
    Yesterday,
    ThisWeek,
    LastWeek,
    ThisMonth,
    LastMonth,
    ThisYear,
    LastYear,
}

impl Period {
    /// Every period, in the order of [`DateText::periods`].
    pub const ALL: [Self; 8] = [
        Self::Today,
        Self::Yesterday,
        Self::ThisWeek,
        Self::LastWeek,
        Self::ThisMonth,
        Self::LastMonth,
        Self::ThisYear,
        Self::LastYear,
    ];

    /// The phrases of the period in `text`.
    pub fn phrases(self, text: &DateText) -> &'static [&'static str] {
        text.periods[self as usize]
    }

    /// The name shown on the tag, in the active language ("Ieri").
    pub fn label(self) -> &'static str {
        self.phrases(text()).first().copied().unwrap_or_default()
    }

    /// The period around the present moment, in the system time zone.
    pub fn current_range(self) -> Option<DateRange> {
        self.range(&Zoned::now())
    }

    /// The period around `now`, as Unix seconds.
    pub fn range(self, now: &Zoned) -> Option<DateRange> {
        let today = now.date();
        let monday = today
            .checked_sub(jiff::Span::new().days(today.weekday().to_monday_zero_offset()))
            .ok()?;
        let month = today.first_of_month();
        let year = today.first_of_year();
        let days = |d: Date, n: i64| d.checked_add(jiff::Span::new().days(n)).ok();
        let months = |d: Date, n: i64| d.checked_add(jiff::Span::new().months(n)).ok();
        let years = |d: Date, n: i64| d.checked_add(jiff::Span::new().years(n)).ok();
        let (from, to) = match self {
            Self::Today => (today, days(today, 1)?),
            Self::Yesterday => (days(today, -1)?, today),
            Self::ThisWeek => (monday, days(monday, 7)?),
            Self::LastWeek => (days(monday, -7)?, monday),
            Self::ThisMonth => (month, months(month, 1)?),
            Self::LastMonth => (months(month, -1)?, month),
            Self::ThisYear => (year, years(year, 1)?),
            Self::LastYear => (years(year, -1)?, year),
        };
        let second = |d: Date| -> Option<u32> {
            let s = d
                .to_zoned_datetime(now.time_zone().clone())
                .ok()?
                .timestamp()
                .as_second();
            u32::try_from(s.max(1)).ok()
        };
        Some(DateRange {
            from: second(from)?,
            to: second(to)?,
        })
    }
}

/// Modification times from `from` (included) to `to` (excluded), in
/// seconds since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DateRange {
    pub from: u32,
    pub to: u32,
}

impl DateRange {
    /// Whether a file modified at `time` is in the range; 0 (unknown)
    /// never is.
    pub const fn contains(self, time: u32) -> bool {
        time != 0 && self.from <= time && time < self.to
    }
}

/// The seconds since the Unix epoch of a Windows `FILETIME` (100 ns since
/// 1601); 0 for times before 1970 or after 2106.
pub fn unix_of_filetime(filetime: u64) -> u32 {
    const EPOCH_DIFFERENCE: u64 = 11_644_473_600;
    (filetime / 10_000_000)
        .checked_sub(EPOCH_DIFFERENCE)
        .and_then(|s| u32::try_from(s).ok())
        .unwrap_or(0)
}

/// A query split into its parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateQuery {
    /// The name searched for, without the date, its connector, the words
    /// for files and the file type.
    pub text: String,
    /// The file type named before the date ("pdf della settimana scorsa").
    pub kind: Option<FileFilter>,
    pub period: Period,
}

/// How strictly [`split`] reads the query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// While typing: the period must come with a word for files, a
    /// connector or a file type.
    Typing,
    /// On <kbd>Tab</kbd>: the period alone is enough.
    Tag,
}

/// Recognises a date in `query`: `"pdf della settimana scorsa"` →
/// (no text, PDF, last week). `None` when the query has no date, or (in
/// [`Mode::Typing`]) nothing says that files are meant.
pub fn split(query: &str, mode: Mode) -> Option<DateQuery> {
    let mut words = tokens(query);
    let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let texts: Vec<&DateText> = keyword_langs().map(of).collect();

    // The longest phrase at the end, or else at the start.
    let mut found: Option<(usize, bool, Period)> = None;
    for text in &texts {
        for period in Period::ALL {
            for phrase in period.phrases(text) {
                let phrase = tokens(&phrase.to_lowercase());
                let n = phrase.len();
                if n == 0 || n > lower.len() || found.is_some_and(|(len, _, _)| len >= n) {
                    continue;
                }
                if lower[lower.len() - n..] == phrase[..] {
                    found = Some((n, true, period));
                } else if lower[..n] == phrase[..] {
                    found = Some((n, false, period));
                }
            }
        }
    }
    let (len, at_end, period) = found?;
    let mut lower = lower;
    if at_end {
        words.truncate(words.len() - len);
        lower.truncate(lower.len() - len);
    } else {
        words.drain(..len);
        lower.drain(..len);
    }

    let is = |word: &str, list: fn(&DateText) -> &'static [&'static str]| {
        texts
            .iter()
            .any(|t| list(t).iter().any(|w| w.to_lowercase() == word))
    };
    let mut linked = false;
    if at_end {
        while lower.last().is_some_and(|w| is(w, |t| t.connectors)) {
            lower.pop();
            words.pop();
            linked = true;
        }
    }
    let before = words.len();
    let (kept, _): (Vec<String>, Vec<String>) = words
        .into_iter()
        .zip(&lower)
        .filter(|(_, l)| !is(l, |t| t.markers))
        .map(|(w, l)| (w, l.clone()))
        .unzip();
    let mut words = kept;
    let marked = words.len() < before;

    let kind = match words.last().and_then(|w| FileFilter::parse(w)) {
        Some(kind) => {
            words.pop();
            Some(kind)
        }
        None => match words.first().and_then(|w| FileFilter::parse(w)) {
            Some(kind) if !at_end => {
                words.remove(0);
                Some(kind)
            }
            _ => None,
        },
    };
    let meant = linked || marked || kind.is_some();
    (mode == Mode::Tag || meant).then(|| DateQuery {
        text: words.join(" "),
        kind,
        period,
    })
}

/// The languages whose words are accepted: the active one, then English.
fn keyword_langs() -> impl Iterator<Item = Lang> {
    let active = i18n::lang();
    std::iter::once(active).chain((active != Lang::En).then_some(Lang::En))
}

/// Splits on spaces and after apostrophes followed by a letter
/// (`dell'anno` → `dell'`, `anno`), keeping the case.
fn tokens(text: &str) -> Vec<String> {
    let text = text.replace(['’', '`'], "'");
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        let mut rest = word;
        while let Some(at) = rest.find('\'') {
            let (head, tail) = rest.split_at(at + 1);
            if !tail.starts_with(char::is_alphabetic) {
                break;
            }
            out.push(head.to_owned());
            rest = tail;
        }
        out.push(rest.to_owned());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_filter::FileKind;
    use crate::i18n::scoped;

    fn typing(q: &str) -> Option<(String, Option<FileFilter>, Period)> {
        split(q, Mode::Typing).map(|d| (d.text, d.kind, d.period))
    }

    fn pdf() -> Option<FileFilter> {
        FileFilter::parse("pdf")
    }

    #[test]
    fn italian_and_english() {
        let _it = scoped(Lang::It);
        assert_eq!(
            typing("file di ieri"),
            Some((String::new(), None, Period::Yesterday))
        );
        assert_eq!(
            typing("pdf della settimana scorsa"),
            Some((String::new(), pdf(), Period::LastWeek))
        );
        assert_eq!(
            typing("Fattura di oggi"),
            Some(("Fattura".into(), None, Period::Today))
        );
        assert_eq!(
            typing("modificati oggi"),
            Some((String::new(), None, Period::Today))
        );
        assert_eq!(
            typing("foto dell'anno scorso"),
            Some((
                String::new(),
                Some(FileFilter::Kind(FileKind::Images)),
                Period::LastYear
            ))
        );
        assert_eq!(
            typing("relazione modificata nel mese scorso"),
            Some(("relazione".into(), None, Period::LastMonth))
        );
        assert_eq!(
            typing("files from yesterday"),
            Some((String::new(), None, Period::Yesterday))
        );
        assert_eq!(
            typing("yesterday's pdf"),
            Some((String::new(), pdf(), Period::Yesterday))
        );
        assert_eq!(
            typing("quest'anno pdf"),
            Some((String::new(), pdf(), Period::ThisYear))
        );
    }

    #[test]
    fn a_period_alone_needs_tab() {
        let _it = scoped(Lang::It);
        assert_eq!(typing("ieri"), None);
        assert_eq!(typing("canzone oggi"), None);
        assert_eq!(typing("fattura"), None);
        assert_eq!(typing("oggi sposi"), None);
        let tag = split("ieri", Mode::Tag).unwrap();
        assert_eq!((tag.text.as_str(), tag.period), ("", Period::Yesterday));
    }

    #[test]
    fn other_languages() {
        let _de = scoped(Lang::De);
        assert_eq!(
            typing("Dateien von letzter Woche"),
            Some((String::new(), None, Period::LastWeek))
        );
        let _hu = scoped(Lang::Hu);
        assert_eq!(
            typing("tegnapi fájlok"),
            Some((String::new(), None, Period::Yesterday))
        );
        let _fr = scoped(Lang::Fr);
        assert_eq!(
            typing("fichiers d'aujourd'hui"),
            Some((String::new(), None, Period::Today))
        );
        let _pl = scoped(Lang::Pl);
        assert_eq!(
            typing("pliki z zeszłego tygodnia"),
            Some((String::new(), None, Period::LastWeek))
        );
    }

    #[test]
    fn every_language_has_every_period() {
        for lang in Lang::ALL {
            let text = of(lang);
            assert!(!text.section.is_empty() && !text.files.is_empty());
            assert!(!text.markers.is_empty(), "{lang:?}");
            for period in Period::ALL {
                assert!(!period.phrases(text).is_empty(), "{lang:?} {period:?}");
            }
        }
    }

    #[test]
    fn ranges_follow_the_local_calendar() {
        // Thursday 2026-12-10, 15:00 in Rome (UTC+1).
        let now: Zoned = "2026-12-10T15:00[Europe/Rome]".parse().unwrap();
        let at = |s: &str| {
            let z: Zoned = format!("{s}[Europe/Rome]").parse().unwrap();
            u32::try_from(z.timestamp().as_second()).unwrap()
        };
        let range = |p: Period| p.range(&now).unwrap();
        assert_eq!(
            range(Period::Today),
            DateRange {
                from: at("2026-12-10T00:00"),
                to: at("2026-12-11T00:00")
            }
        );
        assert_eq!(range(Period::Yesterday).from, at("2026-12-09T00:00"));
        assert_eq!(range(Period::ThisWeek).from, at("2026-12-07T00:00"));
        assert_eq!(range(Period::LastWeek).from, at("2026-11-30T00:00"));
        assert_eq!(range(Period::LastWeek).to, at("2026-12-07T00:00"));
        assert_eq!(range(Period::LastMonth).from, at("2026-11-01T00:00"));
        assert_eq!(range(Period::ThisYear).to, at("2027-01-01T00:00"));
        assert_eq!(range(Period::LastYear).from, at("2025-01-01T00:00"));
        assert!(range(Period::Today).contains(at("2026-12-10T00:30")));
        assert!(!range(Period::Today).contains(at("2026-12-09T23:59")));
        assert!(!range(Period::Today).contains(0));
    }

    #[test]
    fn filetimes() {
        assert_eq!(unix_of_filetime(116_444_736_000_000_000), 0);
        assert_eq!(
            unix_of_filetime(116_444_736_000_000_000 + 10_000_000 * 1_765_000_000),
            1_765_000_000
        );
        assert_eq!(unix_of_filetime(0), 0);
    }
}
