//! World clock, like macOS Spotlight: `ora a Tokyo`, `time in New York`,
//! `Tokyo time` or a bare `ora` answer with the time there, inline in the
//! search bar and in a side panel.
//!
//! Everything is local: the IANA time zone database is embedded in the
//! executable (through `jiff`), and places are matched against an
//! embedded list of cities, countries and zone abbreviations whose names
//! are translated into every supported language (see the `places` module).

mod convert;
mod names;
mod places;
mod query;
mod text;

use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};

pub use convert::TimeConversion;
pub use places::fold;
pub use query::{ClockQuery, parse_query};
pub use text::{ClockText, of, text};

use crate::i18n;

/// Prefix of the ids of world clock rows.
pub const CLOCK_ID_PREFIX: &str = "clock:";
/// Rows shown while a place is still being typed (`ora a San`).
pub const MAX_SUGGESTIONS: usize = 3;

/// The time zone of a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zone {
    /// The zone Windows is set to.
    System,
    /// An IANA zone name (`Asia/Tokyo`).
    Iana(&'static str),
    /// A fixed offset from UTC in seconds (`UTC+3`).
    Fixed(i32),
}

impl Zone {
    fn time_zone(&self) -> TimeZone {
        match self {
            Self::System => TimeZone::system(),
            Self::Iana(name) => TimeZone::get(name).unwrap_or_else(|err| {
                log::warn!("time zone {name}: {err}");
                TimeZone::UTC
            }),
            Self::Fixed(seconds) => {
                TimeZone::fixed(Offset::from_seconds(*seconds).unwrap_or(Offset::UTC))
            }
        }
    }

    fn key(&self) -> String {
        match self {
            Self::System => "local".to_owned(),
            Self::Iana(name) => (*name).to_owned(),
            Self::Fixed(seconds) => format!("fixed{seconds}"),
        }
    }
}

/// A place whose time can be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The name in the active language ("Londra", "Stati Uniti (Washington)").
    pub name: String,
    pub zone: Zone,
}

impl Place {
    /// The place of a bare `ora`: the system zone.
    pub fn local() -> Self {
        Self {
            name: text().local_time.to_owned(),
            zone: Zone::System,
        }
    }

    /// Stable id of its row.
    pub fn id(&self) -> String {
        format!("{CLOCK_ID_PREFIX}{}:{}", self.zone.key(), fold(&self.name))
    }

    /// The time there now, compared with the system zone.
    pub fn read_now(&self) -> Reading {
        self.read(Timestamp::now(), &TimeZone::system())
    }

    /// The time there at `now`, compared with the zone `here`.
    pub fn read(&self, now: Timestamp, here: &TimeZone) -> Reading {
        let tz = self.zone.time_zone();
        let there = now.to_zoned_datetime(tz.clone());
        let local = now.to_zoned_datetime(here.clone());
        let day = if there.date() == local.date() {
            Day::Today
        } else if local.date().tomorrow().is_ok_and(|d| d == there.date()) {
            Day::Tomorrow
        } else if local.date().yesterday().is_ok_and(|d| d == there.date()) {
            Day::Yesterday
        } else {
            Day::Other
        };
        let info = tz.to_offset_info(now);
        let abbreviation = info.abbreviation();
        // Zones without a real abbreviation have "+09" or "-03".
        let abbreviation = (!abbreviation.starts_with(['+', '-'])
            && abbreviation != "UTC"
            && self.zone != Zone::System)
            .then(|| abbreviation.to_owned());
        let date = there.date();
        #[allow(
            clippy::cast_sign_loss,
            clippy::cast_possible_truncation,
            reason = "calendar fields are small and positive"
        )]
        Reading {
            place: self.name.clone(),
            hour: there.hour() as u8,
            minute: there.minute() as u8,
            weekday: there.weekday().to_sunday_zero_offset() as u8,
            year: date.year() as u16,
            month: date.month() as u8,
            date_day: date.day() as u8,
            day,
            offset_seconds: info.offset().seconds(),
            difference_seconds: info.offset().seconds() - local.offset().seconds(),
            abbreviation,
            is_local: self.zone == Zone::System,
        }
    }
}

/// Where the date there falls compared with the date here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Yesterday,
    Today,
    Tomorrow,
    /// More than a day apart (only across the date line).
    Other,
}

/// The time at a place at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub place: String,
    pub hour: u8,
    pub minute: u8,
    /// 0 is Sunday.
    pub weekday: u8,
    pub year: u16,
    pub month: u8,
    pub date_day: u8,
    pub day: Day,
    /// Offset from UTC there.
    pub offset_seconds: i32,
    /// Offset there minus offset here.
    pub difference_seconds: i32,
    /// "JST", "CET"; `None` where the zone has none.
    pub abbreviation: Option<String>,
    /// The system zone (a bare `ora`).
    pub is_local: bool,
}

impl Reading {
    /// "03:45" in the active time format.
    pub fn time(&self) -> String {
        i18n::format_time(self.hour, self.minute)
    }

    /// "Domani", "Oggi", or the weekday when further away.
    pub fn day_label(&self) -> &'static str {
        let t = text();
        match self.day {
            Day::Today => t.today,
            Day::Tomorrow => t.tomorrow,
            Day::Yesterday => t.yesterday,
            Day::Other => self.weekday_name(),
        }
    }

    /// "Domenica".
    pub fn weekday_name(&self) -> &'static str {
        i18n::t().weekdays[usize::from(self.weekday % 7)]
    }

    /// "13/12/2026" in the active date format.
    pub fn date(&self) -> String {
        i18n::format_date(self.year, self.month, self.date_day)
    }

    /// "8 h avanti", "5 h 30 min indietro", "Stessa ora".
    pub fn difference(&self) -> String {
        let t = text();
        let amount = format_duration(self.difference_seconds.unsigned_abs());
        match self.difference_seconds.signum() {
            0 => t.same_time.to_owned(),
            1 => i18n::fill(t.ahead, amount),
            _ => i18n::fill(t.behind, amount),
        }
    }

    /// "UTC+9", "UTC−3:30", "UTC".
    pub fn utc_offset(&self) -> String {
        let s = self.offset_seconds;
        if s == 0 {
            return "UTC".to_owned();
        }
        let sign = if s > 0 { '+' } else { '−' };
        let (hours, minutes) = (s.unsigned_abs() / 3600, s.unsigned_abs() % 3600 / 60);
        if minutes == 0 {
            format!("UTC{sign}{hours}")
        } else {
            format!("UTC{sign}{hours}:{minutes:02}")
        }
    }

    /// "UTC+9 · JST".
    pub fn zone_label(&self) -> String {
        match &self.abbreviation {
            Some(abbreviation) => format!("{} · {abbreviation}", self.utc_offset()),
            None => self.utc_offset(),
        }
    }

    /// The row title: "03:45 · Tokyo".
    pub fn title(&self) -> String {
        format!("{} · {}", self.time(), self.place)
    }

    /// The row subtitle: "Domani, 13/12/2026 · 8 h avanti".
    pub fn subtitle(&self) -> String {
        if self.is_local {
            format!(
                "{}, {} · {}",
                self.weekday_name(),
                self.date(),
                self.zone_label()
            )
        } else {
            format!(
                "{}, {} · {}",
                self.day_label(),
                self.date(),
                self.difference()
            )
        }
    }

    /// After the query in the search bar: "03:45" or "03:45 · Domani".
    pub fn inline(&self) -> String {
        match self.day {
            Day::Today => self.time(),
            _ => format!("{} · {}", self.time(), self.day_label()),
        }
    }

    /// What <kbd>Enter</kbd> copies: "Tokyo: 03:45, Domani 13/12/2026 (UTC+9)".
    pub fn copied(&self) -> String {
        format!(
            "{}: {}, {} {} ({})",
            self.place,
            self.time(),
            self.day_label(),
            self.date(),
            self.utc_offset()
        )
    }

    /// The clock-face emoji closest to the time (🕐 … 🕧).
    pub fn face(&self) -> &'static str {
        const HOURS: [&str; 12] = [
            "🕛", "🕐", "🕑", "🕒", "🕓", "🕔", "🕕", "🕖", "🕗", "🕘", "🕙", "🕚",
        ];
        const HALVES: [&str; 12] = [
            "🕧", "🕜", "🕝", "🕞", "🕟", "🕠", "🕡", "🕢", "🕣", "🕤", "🕥", "🕦",
        ];
        // Round to the nearest half hour.
        let halves = (u32::from(self.hour) * 60 + u32::from(self.minute) + 15) / 30;
        let hour = (halves / 2 % 12) as usize;
        if halves % 2 == 0 {
            HOURS[hour]
        } else {
            HALVES[hour]
        }
    }
}

/// "8 h", "5 h 30 min", "45 min".
fn format_duration(seconds: u32) -> String {
    let t = text();
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    match (hours, minutes) {
        (0, m) => format!("{m} {}", t.minutes),
        (h, 0) => format!("{h} {}", t.hours),
        (h, m) => format!("{h} {} {m} {}", t.hours, t.minutes),
    }
}

/// One world clock row: the time at a place, and for a conversion
/// (`8am PST`) the time it was converted from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub id: String,
    pub reading: Reading,
    pub from: Option<Reading>,
}

impl Answer {
    /// The row title: "03:45 · Tokyo".
    pub fn title(&self) -> String {
        self.reading.title()
    }

    /// The row subtitle; for a conversion "08:00 · PST → Oggi, 12/12/2026".
    pub fn subtitle(&self) -> String {
        match &self.from {
            Some(from) => format!(
                "{} {} → {}, {}",
                from.time(),
                from.place,
                self.reading.day_label(),
                self.reading.date()
            ),
            None => self.reading.subtitle(),
        }
    }

    /// After the query in the search bar.
    pub fn inline(&self) -> String {
        match &self.from {
            Some(_) => format!("{} · {}", self.reading.inline(), self.reading.place),
            None => self.reading.inline(),
        }
    }

    /// What <kbd>Enter</kbd> copies.
    pub fn copied(&self) -> String {
        match &self.from {
            Some(from) => format!(
                "{} {} = {} {} ({} {})",
                from.time(),
                from.place,
                self.reading.time(),
                self.reading.place,
                self.reading.day_label(),
                self.reading.date()
            ),
            None => self.reading.copied(),
        }
    }
}

/// The world clock rows of `raw`: a conversion (`8am PST`, `15:00 a
/// Tokyo`, `10:30 CET in Tokyo`), or the time at the places it asks for.
pub fn answers(raw: &str) -> Vec<Answer> {
    answers_at(raw, Timestamp::now(), &TimeZone::system())
}

/// [`answers`] at `now`, seen from the zone `here`.
pub fn answers_at(raw: &str, now: Timestamp, here: &TimeZone) -> Vec<Answer> {
    if let Some(conversion) = convert::parse(raw) {
        return conversion
            .read(now, here)
            .map(|(from, to)| Answer {
                id: conversion.id(),
                reading: to,
                from: Some(from),
            })
            .into_iter()
            .collect();
    }
    places_for(raw)
        .into_iter()
        .map(|place| Answer {
            id: place.id(),
            reading: place.read(now, here),
            from: None,
        })
        .collect()
}

/// The places a world clock question asks for: the system zone for a bare
/// `ora`, the place named, or up to [`MAX_SUGGESTIONS`] places starting
/// with what was typed. Empty when `raw` is not such a question.
pub fn places_for(raw: &str) -> Vec<Place> {
    let Some(query) = parse_query(raw) else {
        return Vec::new();
    };
    match query.place {
        None => vec![Place::local()],
        Some(name) => places::find(&name, MAX_SUGGESTIONS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    fn at(rfc3339: &str) -> Timestamp {
        rfc3339.parse().unwrap()
    }

    fn rome() -> TimeZone {
        TimeZone::get("Europe/Rome").unwrap()
    }

    #[test]
    fn tokyo_from_rome() {
        let _it = scoped(Lang::It);
        let tokyo = &places_for("ora a Tokyo")[0];
        assert_eq!(tokyo.name, "Tokyo");
        let r = tokyo.read(at("2026-12-12T19:45:00Z"), &rome());
        assert_eq!(r.time(), "04:45");
        assert_eq!(r.day, Day::Tomorrow);
        assert_eq!(r.title(), "04:45 · Tokyo");
        assert_eq!(r.subtitle(), "Domani, 13/12/2026 · 8 h avanti");
        assert_eq!(r.inline(), "04:45 · Domani");
        assert_eq!(r.zone_label(), "UTC+9 · JST");
        assert_eq!(r.face(), "🕔");
    }

    #[test]
    fn half_hours_and_behind() {
        let _en = scoped(Lang::En);
        let r = places_for("time in Mumbai")[0].read(at("2026-07-01T10:00:00Z"), &rome());
        assert_eq!(r.time(), "15:30");
        assert_eq!(r.difference(), "3 h 30 min ahead");
        assert_eq!(r.utc_offset(), "UTC+5:30");
        let ny = &places_for("new york time")[0];
        let r = ny.read(at("2026-07-01T02:00:00Z"), &rome());
        assert_eq!(r.time(), "22:00");
        assert_eq!(r.day, Day::Yesterday);
        assert_eq!(r.difference(), "6 h behind");
        assert_eq!(r.abbreviation.as_deref(), Some("EDT"));
        assert_eq!(r.utc_offset(), "UTC−4");
    }

    #[test]
    fn same_zone_and_fixed_offsets() {
        let _it = scoped(Lang::It);
        let milano = &places_for("ora a Milano")[0];
        let r = milano.read(at("2026-12-12T19:45:00Z"), &rome());
        assert_eq!(r.difference(), "Stessa ora");
        assert_eq!(r.subtitle(), "Oggi, 12/12/2026 · Stessa ora");
        let utc3 = &places_for("ora UTC+3")[0];
        assert_eq!(utc3.name, "UTC+3");
        let r = utc3.read(at("2026-12-12T19:45:00Z"), &rome());
        assert_eq!(r.time(), "22:45");
        assert_eq!(r.difference(), "2 h avanti");
    }

    #[test]
    fn bare_keyword_is_local_time() {
        let _it = scoped(Lang::It);
        let places = places_for("ora");
        assert_eq!(places, vec![Place::local()]);
        assert_eq!(places[0].name, "Ora locale");
        assert!(places_for("oracle").is_empty());
        assert!(places_for("ora a Xyzzyq").is_empty());
    }

    #[test]
    fn ids_are_stable_and_distinct() {
        let _it = scoped(Lang::It);
        let a = places_for("ora a Londra")[0].id();
        assert_eq!(a, "clock:Europe/London:londra");
        assert_ne!(a, places_for("ora a Parigi")[0].id());
    }

    #[test]
    fn faces() {
        let reading = |hour, minute| Reading {
            place: String::new(),
            hour,
            minute,
            weekday: 0,
            year: 2026,
            month: 1,
            date_day: 1,
            day: Day::Today,
            offset_seconds: 0,
            difference_seconds: 0,
            abbreviation: None,
            is_local: false,
        };
        assert_eq!(reading(0, 0).face(), "🕛");
        assert_eq!(reading(12, 10).face(), "🕛");
        assert_eq!(reading(15, 20).face(), "🕞");
        assert_eq!(reading(23, 50).face(), "🕛");
    }
}
