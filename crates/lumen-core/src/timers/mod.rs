//! Timers, a stopwatch and alarms, shown in a floating window like the
//! notes. They keep running while the window is closed: when a timer ends
//! or an alarm is due, the window appears and a system sound plays.
//!
//! [`Board`] is the whole state, saved as `%APPDATA%\Lumen\timers.json`
//! so that timers and alarms survive a restart of `Lumen` (or of Windows).
//! Times are milliseconds since the Unix epoch; alarms are wall-clock
//! times in the local time zone, so they follow daylight-saving changes.

pub mod query;
mod text;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
pub use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub use text::{TimersText, keyword_texts, of, text};

/// A minute, in milliseconds.
pub const MINUTE: i64 = 60_000;
/// How long "snooze" postpones an alarm.
pub const SNOOZE_MINUTES: i64 = 5;
/// The longest timer, in milliseconds (99 hours).
pub const MAX_TIMER: i64 = 99 * 60 * MINUTE;
/// An alarm missed by more than this (the PC was off) does not ring.
const MISSED_ALARM_GRACE: i64 = 60 * MINUTE;
/// The most timers and alarms kept, each.
const MAX_ENTRIES: usize = 50;

/// The sounds to choose from: the alarm of the Windows sound scheme, then
/// the alarms and ring tones in `C:\Windows\Media`.
pub const SOUNDS: [&str; 21] = [
    "default", "Alarm01", "Alarm02", "Alarm03", "Alarm04", "Alarm05", "Alarm06", "Alarm07",
    "Alarm08", "Alarm09", "Alarm10", "Ring01", "Ring02", "Ring03", "Ring04", "Ring05", "Ring06",
    "Ring07", "Ring08", "Ring09", "Ring10",
];

/// Milliseconds since the Unix epoch, now.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The pages of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tab {
    #[default]
    Timer,
    Stopwatch,
    Alarm,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Timer, Self::Stopwatch, Self::Alarm];

    /// The tab's name, in the active language.
    pub fn title(self) -> &'static str {
        let t = text();
        match self {
            Self::Timer => t.timer.title,
            Self::Stopwatch => t.stopwatch.title,
            Self::Alarm => t.alarms_tab,
        }
    }

    /// The next tab (or the previous one), wrapping around.
    #[must_use]
    pub fn cycle(self, forward: bool) -> Self {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        let n = Self::ALL.len();
        Self::ALL[if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        }]
    }
}

/// A countdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    pub id: u64,
    #[serde(default)]
    pub label: String,
    /// The length it was started with.
    pub duration_ms: i64,
    /// When it ends, while it runs.
    pub ends_at: Option<i64>,
    /// What is left, while it is paused.
    pub left_ms: i64,
}

impl Timer {
    /// What is left at `now` (never below zero).
    pub fn left(&self, now: i64) -> i64 {
        match self.ends_at {
            Some(end) => (end - now).max(0),
            None => self.left_ms.max(0),
        }
    }

    pub const fn is_running(&self) -> bool {
        self.ends_at.is_some()
    }

    /// How much has passed, from 0 to 1.
    #[allow(clippy::cast_precision_loss, reason = "a progress bar")]
    pub fn progress(&self, now: i64) -> f32 {
        if self.duration_ms <= 0 {
            return 1.;
        }
        (1. - self.left(now) as f32 / self.duration_ms as f32).clamp(0., 1.)
    }
}

/// The stopwatch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stopwatch {
    /// When it was (re)started, while it runs.
    pub started_at: Option<i64>,
    /// Time counted before the last start.
    pub elapsed_ms: i64,
    /// The total time at each lap, oldest first.
    pub laps: Vec<i64>,
}

impl Stopwatch {
    /// The time counted at `now`.
    pub fn elapsed(&self, now: i64) -> i64 {
        self.elapsed_ms + self.started_at.map_or(0, |start| (now - start).max(0))
    }

    pub const fn is_running(&self) -> bool {
        self.started_at.is_some()
    }

    /// Neither running nor showing a time.
    pub fn is_reset(&self) -> bool {
        self.started_at.is_none() && self.elapsed_ms == 0 && self.laps.is_empty()
    }
}

/// An alarm: a time of day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    pub id: u64,
    pub hour: u8,
    pub minute: u8,
    #[serde(default)]
    pub label: String,
    /// Rings every day; otherwise it switches itself off after ringing.
    pub repeat: bool,
    pub enabled: bool,
    /// When it rings next, while enabled (also a snoozed ring).
    pub next: Option<i64>,
}

/// Something that ended or is due: the window shows it until dismissed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ring {
    /// A timer ended; it can be started again with the same length.
    Timer { duration_ms: i64, label: String },
    /// An alarm is due; it can be snoozed.
    Alarm {
        id: u64,
        hour: u8,
        minute: u8,
        label: String,
    },
}

impl Ring {
    pub fn label(&self) -> &str {
        match self {
            Self::Timer { label, .. } | Self::Alarm { label, .. } => label,
        }
    }
}

/// Every timer, the stopwatch and every alarm.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    next_id: u64,
    pub timers: Vec<Timer>,
    pub stopwatch: Stopwatch,
    pub alarms: Vec<Alarm>,
}

impl Board {
    /// Reads `timers.json`; empty if it is missing or unreadable.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&text)
            .inspect_err(|err| log::warn!("cannot read {}: {err}", path.display()))
            .unwrap_or_default()
    }

    /// Writes `timers.json` (through a temporary file).
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let json = serde_json::to_string_pretty(self).expect("timers always serialize");
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        std::fs::write(&tmp, json).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
    }

    fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Starts a timer of `duration_ms` (clamped to 1 s … 99 h).
    pub fn add_timer(&mut self, duration_ms: i64, label: &str, now: i64) -> u64 {
        let duration_ms = duration_ms.clamp(1000, MAX_TIMER);
        let id = self.new_id();
        self.timers.push(Timer {
            id,
            label: label.trim().to_owned(),
            duration_ms,
            ends_at: Some(now + duration_ms),
            left_ms: duration_ms,
        });
        if self.timers.len() > MAX_ENTRIES {
            self.timers.remove(0);
        }
        id
    }

    /// Pauses a running timer or resumes a paused one.
    pub fn toggle_timer(&mut self, id: u64, now: i64) {
        if let Some(timer) = self.timers.iter_mut().find(|t| t.id == id) {
            match timer.ends_at.take() {
                Some(end) => timer.left_ms = (end - now).max(0),
                None => timer.ends_at = Some(now + timer.left_ms.max(0)),
            }
        }
    }

    /// Starts a timer again from its full length.
    pub fn restart_timer(&mut self, id: u64, now: i64) {
        if let Some(timer) = self.timers.iter_mut().find(|t| t.id == id) {
            timer.ends_at = Some(now + timer.duration_ms);
            timer.left_ms = timer.duration_ms;
        }
    }

    pub fn remove_timer(&mut self, id: u64) {
        self.timers.retain(|t| t.id != id);
    }

    /// Starts or stops the stopwatch.
    pub fn toggle_stopwatch(&mut self, now: i64) {
        let watch = &mut self.stopwatch;
        match watch.started_at.take() {
            Some(start) => watch.elapsed_ms += (now - start).max(0),
            None => watch.started_at = Some(now),
        }
    }

    /// Records a lap of the running stopwatch.
    pub fn lap(&mut self, now: i64) {
        if self.stopwatch.is_running() {
            let elapsed = self.stopwatch.elapsed(now);
            self.stopwatch.laps.push(elapsed);
        }
    }

    pub fn reset_stopwatch(&mut self) {
        self.stopwatch = Stopwatch::default();
    }

    /// Adds an alarm at `hour:minute`, switched on.
    pub fn add_alarm(&mut self, hour: u8, minute: u8, label: &str, now: i64, tz: &TimeZone) -> u64 {
        let id = self.new_id();
        self.alarms.push(Alarm {
            id,
            hour: hour.min(23),
            minute: minute.min(59),
            label: label.trim().to_owned(),
            repeat: false,
            enabled: true,
            next: next_occurrence(hour, minute, now, tz),
        });
        self.alarms.sort_by_key(|a| (a.hour, a.minute, a.id));
        if self.alarms.len() > MAX_ENTRIES {
            self.alarms
                .retain(|a| a.id != self.next_id - MAX_ENTRIES as u64);
        }
        id
    }

    /// Switches an alarm on (for its next occurrence) or off.
    pub fn toggle_alarm(&mut self, id: u64, now: i64, tz: &TimeZone) {
        if let Some(alarm) = self.alarms.iter_mut().find(|a| a.id == id) {
            alarm.enabled = !alarm.enabled;
            alarm.next = alarm
                .enabled
                .then(|| next_occurrence(alarm.hour, alarm.minute, now, tz))
                .flatten();
        }
    }

    /// Switches between "once" and "every day".
    pub fn toggle_repeat(&mut self, id: u64) {
        if let Some(alarm) = self.alarms.iter_mut().find(|a| a.id == id) {
            alarm.repeat = !alarm.repeat;
        }
    }

    pub fn remove_alarm(&mut self, id: u64) {
        self.alarms.retain(|a| a.id != id);
    }

    /// Rings the alarm `id` again in [`SNOOZE_MINUTES`].
    pub fn snooze(&mut self, id: u64, now: i64) {
        if let Some(alarm) = self.alarms.iter_mut().find(|a| a.id == id) {
            alarm.enabled = true;
            alarm.next = Some(now + SNOOZE_MINUTES * MINUTE);
        }
    }

    /// The timers that ended and the alarms that are due at `now`. Ended
    /// timers are removed; a daily alarm moves to its next day, another
    /// switches off. An alarm missed by more than an hour (the PC was off)
    /// does not ring.
    pub fn take_due(&mut self, now: i64, tz: &TimeZone) -> Vec<Ring> {
        let mut rings = Vec::new();
        self.timers.retain(|timer| {
            let ended = timer.ends_at.is_some_and(|end| end <= now);
            if ended {
                rings.push(Ring::Timer {
                    duration_ms: timer.duration_ms,
                    label: timer.label.clone(),
                });
            }
            !ended
        });
        for alarm in &mut self.alarms {
            let Some(next) = alarm.next.filter(|n| *n <= now && alarm.enabled) else {
                continue;
            };
            if now - next <= MISSED_ALARM_GRACE {
                rings.push(Ring::Alarm {
                    id: alarm.id,
                    hour: alarm.hour,
                    minute: alarm.minute,
                    label: alarm.label.clone(),
                });
            }
            if alarm.repeat {
                alarm.next = next_occurrence(alarm.hour, alarm.minute, now, tz);
            } else {
                alarm.enabled = false;
                alarm.next = None;
            }
        }
        rings
    }

    /// The next time something ends or rings.
    pub fn next_due(&self) -> Option<i64> {
        let timers = self.timers.iter().filter_map(|t| t.ends_at);
        let alarms = self
            .alarms
            .iter()
            .filter(|a| a.enabled)
            .filter_map(|a| a.next);
        timers.chain(alarms).min()
    }

    /// A timer or the stopwatch is counting (the window redraws).
    pub fn is_counting(&self) -> bool {
        self.stopwatch.is_running() || self.timers.iter().any(Timer::is_running)
    }

    /// Alarms switched on.
    pub fn enabled_alarms(&self) -> usize {
        self.alarms.iter().filter(|a| a.enabled).count()
    }
}

/// The next `hour:minute` in `tz` after `now`.
pub fn next_occurrence(hour: u8, minute: u8, now: i64, tz: &TimeZone) -> Option<i64> {
    let now = Timestamp::from_millisecond(now)
        .ok()?
        .to_zoned_datetime(tz.clone());
    let today = now
        .date()
        .at(i8::try_from(hour).ok()?, i8::try_from(minute).ok()?, 0, 0)
        .to_zoned_datetime(tz.clone())
        .ok()?;
    let at = if today.timestamp() > now.timestamp() {
        today
    } else {
        now.date()
            .tomorrow()
            .ok()?
            .at(i8::try_from(hour).ok()?, i8::try_from(minute).ok()?, 0, 0)
            .to_zoned_datetime(tz.clone())
            .ok()?
    };
    Some(at.timestamp().as_millisecond())
}

/// `4:05`, `1:04:05`: a countdown, rounded up to the second.
pub fn format_countdown(ms: i64) -> String {
    let total = (ms.max(0) + 999) / 1000;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// `00:12,34`, `1:02:03,45`: a stopwatch time, in hundredths, with the
/// decimal separator of the active language.
pub fn format_stopwatch(ms: i64) -> String {
    let ms = ms.max(0);
    let centi = ms / 10 % 100;
    let total = ms / 1000;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    let sep = crate::i18n::current().number.decimal;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}{sep}{centi:02}")
    } else {
        format!("{m:02}:{s:02}{sep}{centi:02}")
    }
}

/// `5 min`, `1 h 30 min`, `45 s`: a length in words.
pub fn format_length(ms: i64) -> String {
    let total = (ms.max(0) + 999) / 1000;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(format!("{h} h"));
    }
    if m > 0 {
        parts.push(format!("{m} min"));
    }
    if s > 0 || parts.is_empty() {
        parts.push(format!("{s} s"));
    }
    parts.join(" ")
}

/// `7 h 05 min`, `12 min`, `< 1 min`: how long until something rings.
pub fn format_until(ms: i64) -> String {
    let minutes = (ms.max(0) + MINUTE - 1) / MINUTE;
    let (h, m) = (minutes / 60, minutes % 60);
    if h > 0 {
        format!("{h} h {m:02} min")
    } else if m > 0 {
        format!("{m} min")
    } else {
        "< 1 min".to_owned()
    }
}

/// `07:30`.
pub fn format_time_of_day(hour: u8, minute: u8) -> String {
    format!("{hour:02}:{minute:02}")
}

/// The local `hh:mm` of `at`, in `tz`.
pub fn local_time_of(at: i64, tz: &TimeZone) -> Option<String> {
    let zoned = Timestamp::from_millisecond(at)
        .ok()?
        .to_zoned_datetime(tz.clone());
    Some(format!("{:02}:{:02}", zoned.hour(), zoned.minute()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rome() -> TimeZone {
        TimeZone::get("Europe/Rome").unwrap()
    }

    /// 2026-12-13 20:00 in Rome.
    fn evening() -> i64 {
        "2026-12-13T19:00:00Z"
            .parse::<Timestamp>()
            .unwrap()
            .as_millisecond()
    }

    #[test]
    fn timers_count_down_pause_and_end() {
        let mut board = Board::default();
        let id = board.add_timer(5 * MINUTE, " pasta ", 0);
        assert_eq!(board.timers[0].label, "pasta");
        assert_eq!(board.timers[0].left(MINUTE), 4 * MINUTE);
        board.toggle_timer(id, MINUTE);
        assert!(!board.timers[0].is_running());
        assert_eq!(board.timers[0].left(10 * MINUTE), 4 * MINUTE);
        assert_eq!(board.next_due(), None);
        board.toggle_timer(id, 10 * MINUTE);
        assert_eq!(board.next_due(), Some(14 * MINUTE));
        assert!(board.take_due(14 * MINUTE - 1, &rome()).is_empty());
        let rings = board.take_due(14 * MINUTE, &rome());
        assert_eq!(
            rings,
            [Ring::Timer {
                duration_ms: 5 * MINUTE,
                label: "pasta".into()
            }]
        );
        assert!(board.timers.is_empty());
    }

    #[test]
    fn stopwatch_laps_and_pauses() {
        let mut board = Board::default();
        board.toggle_stopwatch(1000);
        board.lap(3000);
        board.toggle_stopwatch(4000);
        assert_eq!(board.stopwatch.elapsed(9000), 3000);
        board.lap(9000); // stopped: no lap
        board.toggle_stopwatch(10_000);
        assert_eq!(board.stopwatch.elapsed(11_000), 4000);
        assert_eq!(board.stopwatch.laps, [2000]);
        board.reset_stopwatch();
        assert!(board.stopwatch.is_reset());
    }

    #[test]
    fn alarms_ring_at_the_next_occurrence() {
        let tz = rome();
        let now = evening();
        let mut board = Board::default();
        let morning = board.add_alarm(7, 30, "", now, &tz);
        let late = board.add_alarm(22, 0, "film", now, &tz);
        // Sorted by time of day.
        assert_eq!(board.alarms[0].id, morning);
        let at_22 = now + 2 * 60 * MINUTE;
        assert_eq!(board.alarms[1].next, Some(at_22));
        assert_eq!(
            board.alarms[0].next,
            Some(now + 11 * 60 * MINUTE + 30 * MINUTE)
        );
        assert_eq!(board.next_due(), Some(at_22));
        board.toggle_repeat(late);
        let rings = board.take_due(at_22 + 1000, &tz);
        assert!(matches!(&rings[..], [Ring::Alarm { id, .. }] if *id == late));
        // Daily: tomorrow at 22:00, still on.
        let alarm = board.alarms.iter().find(|a| a.id == late).unwrap();
        assert!(alarm.enabled);
        assert_eq!(alarm.next, Some(at_22 + 24 * 60 * MINUTE));
        // Once: off after ringing.
        let at_730 = now + 11 * 60 * MINUTE + 30 * MINUTE;
        assert_eq!(board.take_due(at_730, &tz).len(), 1);
        assert!(!board.alarms[0].enabled);
        assert_eq!(board.alarms[0].next, None);
    }

    #[test]
    fn snooze_and_missed_alarms() {
        let tz = rome();
        let now = evening();
        let mut board = Board::default();
        let id = board.add_alarm(21, 0, "", now, &tz);
        let at_21 = now + 60 * MINUTE;
        assert_eq!(board.take_due(at_21, &tz).len(), 1);
        board.snooze(id, at_21);
        assert_eq!(board.next_due(), Some(at_21 + 5 * MINUTE));
        assert_eq!(board.take_due(at_21 + 5 * MINUTE, &tz).len(), 1);
        // The PC was off for hours: switched off without ringing.
        board.toggle_alarm(id, now, &tz);
        assert!(board.take_due(at_21 + 3 * 60 * MINUTE, &tz).is_empty());
        assert!(!board.alarms[0].enabled);
    }

    #[test]
    fn alarms_follow_daylight_saving() {
        let tz = rome();
        // 2026-03-28 12:00 in Rome (UTC+1); clocks go forward that night.
        let now = "2026-03-28T11:00:00Z"
            .parse::<Timestamp>()
            .unwrap()
            .as_millisecond();
        let next = next_occurrence(7, 0, now, &tz).unwrap();
        // 07:00 CEST (UTC+2) = 05:00 UTC.
        let expected = "2026-03-29T05:00:00Z".parse::<Timestamp>().unwrap();
        assert_eq!(next, expected.as_millisecond());
    }

    #[test]
    fn formats() {
        let _it = crate::i18n::scoped(crate::i18n::Lang::It);
        assert_eq!(format_countdown(4 * MINUTE + 5_001), "4:06");
        assert_eq!(format_countdown(64 * MINUTE + 5_000), "1:04:05");
        assert_eq!(format_countdown(0), "0:00");
        assert_eq!(format_stopwatch(12_345), "00:12,34");
        assert_eq!(format_stopwatch(3_723_450), "1:02:03,45");
        assert_eq!(format_length(90 * MINUTE), "1 h 30 min");
        assert_eq!(format_length(45_000), "45 s");
        assert_eq!(format_until(7 * 60 * MINUTE + 5 * MINUTE), "7 h 05 min");
        assert_eq!(format_until(30_000), "1 min");
        assert_eq!(format_time_of_day(7, 5), "07:05");
    }

    #[test]
    fn board_round_trips() {
        let dir = std::env::temp_dir().join(format!("lumen-timers-{}", std::process::id()));
        let path = dir.join("timers.json");
        let mut board = Board::default();
        board.add_timer(MINUTE, "tè", 0);
        board.add_alarm(6, 45, "palestra", evening(), &rome());
        board.toggle_stopwatch(5);
        board.save(&path).unwrap();
        assert_eq!(Board::load(&path), board);
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Board::load(&path), Board::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
