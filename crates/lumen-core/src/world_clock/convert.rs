//! Converts a time of day between places, like Spotlight: `8am PST` gives
//! the local time when it is 8:00 in California, `15:00 a Tokyo` the local
//! time when it is 15:00 in Tokyo, `10:30 CET in Tokyo` the time in Tokyo
//! when it is 10:30 in central Europe. The day is today in the first place.
//!
//! Times: `8`, `8am`, `8 pm`, `8:30`, `8.30`, `20:30`, `8:30 p.m.`, `15h`,
//! `15h30`. Places must be named exactly (no suggestions), so `8 mil`
//! or `5 km` are not times.

use jiff::Timestamp;
use jiff::tz::TimeZone;

use super::{Place, Reading, places};
use crate::i18n;
use crate::util::strip_word;

/// A time to convert: when it is `hour:minute` at `from`, what time is it
/// at `to`?
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeConversion {
    pub hour: u8,
    pub minute: u8,
    pub from: Place,
    pub to: Place,
}

impl TimeConversion {
    /// Stable id of its row.
    pub fn id(&self) -> String {
        format!(
            "{}convert:{:02}{:02}:{}>{}",
            super::CLOCK_ID_PREFIX,
            self.hour,
            self.minute,
            self.from.id(),
            self.to.id()
        )
    }

    /// The readings at both places, on today's date at `from` (seen at
    /// `now`). The day of `from` is relative to the zone `here`, the day
    /// of `to` to the date at `from` (`11 pm New York` is tomorrow here).
    pub fn read(&self, now: Timestamp, here: &TimeZone) -> Option<(Reading, Reading)> {
        let from_tz = self.from.zone.time_zone();
        let date = now.to_zoned_datetime(from_tz.clone()).date();
        #[allow(
            clippy::cast_possible_wrap,
            reason = "validated: hour < 24, minute < 60"
        )]
        let at = date
            .at(self.hour as i8, self.minute as i8, 0, 0)
            .to_zoned_datetime(from_tz)
            .ok()?
            .timestamp();
        let from_tz = self.from.zone.time_zone();
        Some((self.from.read(at, here), self.to.read(at, &from_tz)))
    }
}

/// The conversion asked for by `raw`, if any.
pub fn parse(raw: &str) -> Option<TimeConversion> {
    let (hour, minute, rest) = parse_time(raw.trim())?;
    let rest = rest.trim().trim_end_matches('?').trim_end();
    if rest.is_empty() {
        return None;
    }
    let (from, to) = split_places(rest)?;
    (from.zone != to.zone || from.name != to.name).then_some(TimeConversion {
        hour,
        minute,
        from,
        to,
    })
}

/// Words that send a time to another place ("in", "to", "a").
fn connectors() -> impl Iterator<Item = &'static str> {
    i18n::keyword_languages().flat_map(|m| m.connectors.iter().copied())
}

/// `PST` (to local), `in Tokyo` / `a Tokyo` (Tokyo to local), or
/// `CET in Tokyo` (CET to Tokyo).
fn split_places(rest: &str) -> Option<(Place, Place)> {
    if let Some(from) = places::find_exact(rest) {
        return Some((from, Place::local()));
    }
    // "a Tokyo": the time is in Tokyo.
    for connector in connectors() {
        if let Some(place) = strip_word(rest, connector).filter(|p| !p.is_empty())
            && let Some(from) = places::find_exact(place)
        {
            return Some((from, Place::local()));
        }
    }
    // "CET in Tokyo".
    let words: Vec<(usize, &str)> = rest
        .split_whitespace()
        .map(|w| (w.as_ptr() as usize - rest.as_ptr() as usize, w))
        .collect();
    for &(start, word) in words.iter().skip(1) {
        if connectors().any(|c| i18n::is_lowercase_of(word, c)) {
            let from = places::find_exact(rest[..start].trim())?;
            let to = places::find_exact(rest[start + word.len()..].trim())?;
            return Some((from, to));
        }
    }
    None
}

/// A time of day at the start of `text`, and what follows it.
fn parse_time(text: &str) -> Option<(u8, u8, &str)> {
    let digits_end = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let end = digits_end(text);
    if end == 0 || end > 2 {
        return None;
    }
    let mut hour: u8 = text[..end].parse().ok()?;
    let mut rest = &text[end..];
    let mut minute = 0;
    let mut explicit = false;
    // ":30", ".30", "h30", "h".
    if let Some(after) = rest
        .strip_prefix(':')
        .or_else(|| rest.strip_prefix('.'))
        .filter(|a| digits_end(a) == 2)
    {
        minute = after[..2].parse().ok()?;
        rest = &after[2..];
        explicit = true;
    } else if let Some(after) = rest.strip_prefix(['h', 'H']) {
        let n = digits_end(after);
        if n == 2 {
            minute = after[..2].parse().ok()?;
            rest = &after[2..];
        } else if n == 0 && (after.is_empty() || after.starts_with(char::is_whitespace)) {
            rest = after;
        } else {
            return None;
        }
        explicit = true;
    }
    // "am", " pm", " p.m.".
    let trimmed = rest.trim_start();
    for (suffix, pm) in [("a.m.", false), ("p.m.", true), ("am", false), ("pm", true)] {
        if let Some(after) = strip_ci(trimmed, suffix)
            && (after.is_empty() || after.starts_with(char::is_whitespace))
        {
            if !(1..=12).contains(&hour) {
                return None;
            }
            hour = match (hour, pm) {
                (12, false) => 0,
                (12, true) => 12,
                (h, true) => h + 12,
                (h, false) => h,
            };
            rest = after;
            explicit = true;
            break;
        }
    }
    if hour > 23 || minute > 59 {
        return None;
    }
    // A bare number needs a space before the place ("8 PST").
    if !explicit && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some((hour, minute, rest))
}

/// `text` without the leading `prefix`, ignoring ASCII case.
fn strip_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};
    use crate::world_clock::Day;

    fn rome() -> TimeZone {
        TimeZone::get("Europe/Rome").unwrap()
    }

    /// Readings at 2026-12-12 12:00 UTC, seen from Rome.
    fn convert(raw: &str) -> Option<(Reading, Reading)> {
        let now: Timestamp = "2026-12-12T12:00:00Z".parse().unwrap();
        let mut conversion = parse(raw)?;
        // "Local time" is the PC's zone: pin it to Rome, like the expected
        // readings, so the tests pass on any machine.
        if conversion.to.zone == crate::world_clock::Zone::System {
            conversion.to.zone = crate::world_clock::Zone::Iana("Europe/Rome");
        }
        conversion.read(now, &rome())
    }

    #[test]
    fn times() {
        assert_eq!(parse_time("8am PST"), Some((8, 0, " PST")));
        assert_eq!(parse_time("8 PM x"), Some((20, 0, " x")));
        assert_eq!(parse_time("12am x"), Some((0, 0, " x")));
        assert_eq!(parse_time("12 p.m. x"), Some((12, 0, " x")));
        assert_eq!(parse_time("8:30pm x"), Some((20, 30, " x")));
        assert_eq!(parse_time("20.15 x"), Some((20, 15, " x")));
        assert_eq!(parse_time("15h x"), Some((15, 0, " x")));
        assert_eq!(parse_time("15h30 x"), Some((15, 30, " x")));
        assert_eq!(parse_time("8 x"), Some((8, 0, " x")));
        for bad in ["25:00 x", "13pm x", "8:7 x", "8km", "123 x", "x 8", "8h5 x"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn to_local_time() {
        let _it = scoped(Lang::It);
        let (from, to) = convert("8am PST").unwrap();
        assert_eq!(from.time(), "08:00");
        assert_eq!(from.place, "PST");
        assert_eq!(to.time(), "17:00");
        assert_eq!(to.place, "Ora locale");
        assert_eq!(to.day, Day::Today);
        let (_, to) = convert("15:00 a Tokyo").unwrap();
        assert_eq!(to.time(), "07:00");
        let (_, to) = convert("11 pm New York").unwrap();
        assert_eq!(to.time(), "05:00");
        assert_eq!(to.day, Day::Tomorrow);
    }

    #[test]
    fn between_places() {
        let _en = scoped(Lang::En);
        let (from, to) = convert("10:30 CET in Tokyo").unwrap();
        assert_eq!(from.time(), "10:30");
        assert_eq!(to.time(), "18:30");
        assert_eq!(to.place, "Tokyo");
        let (_, to) = convert("9am London to New York").unwrap();
        assert_eq!(to.time(), "04:00");
        let (_, to) = convert("6pm Rio de Janeiro").unwrap();
        assert_eq!(to.time(), "22:00");
    }

    #[test]
    fn not_conversions() {
        let _it = scoped(Lang::It);
        for raw in [
            "2 h in min",
            "5 km",
            "8 mil",
            "3 + 4",
            "8am",
            "2024 Tokyo",
            "ora a Tokyo",
        ] {
            assert_eq!(parse(raw), None, "{raw}");
        }
    }
}
