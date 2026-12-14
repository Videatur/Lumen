//! The clipboard history, like Spotlight's and Raycast's: the text and
//! links the user copies, kept for a chosen time, searched and pasted
//! again from the launcher.
//!
//! The platform layer watches the clipboard and hands each new copy to
//! [`ClipboardHistory::record`], which leaves out what must not be kept
//! (the history is off, the copy comes from an ignored program, it is
//! blank or too large). Entries are written to one file, encrypted for
//! the user by a [`DataProtector`], on a thread of their own.

mod text;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

pub use text::{ClipboardText, keyword_texts, of, text};

use crate::config::ClipboardConfig;
use crate::matcher::{self, Query};
use crate::platform::DataProtector;
use crate::{Error, Result, i18n};

/// Most entries kept; the oldest go first.
pub const MAX_CLIPS: usize = 500;
/// Larger copies (a whole file's text) are not kept.
pub const MAX_TEXT_BYTES: usize = 256 * 1024;
/// Only the start of an entry is searched, so typing stays instant.
const SEARCH_PREFIX: usize = 4096;
/// Longest title shown in the list.
const TITLE_CHARS: usize = 200;
/// The file of the history, in its folder.
const FILE_NAME: &str = "history.bin";

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// How long entries are kept, like Spotlight's choices (plus a month).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Retention {
    #[serde(rename = "30m")]
    HalfHour,
    #[serde(rename = "8h")]
    EightHours,
    #[default]
    #[serde(rename = "7d")]
    Week,
    #[serde(rename = "30d")]
    Month,
}

impl Retention {
    /// In the order the settings cycle them.
    pub const ALL: [Self; 4] = [Self::HalfHour, Self::EightHours, Self::Week, Self::Month];

    /// The time an entry is kept, in milliseconds.
    pub const fn millis(self) -> i64 {
        const MINUTE: i64 = 60_000;
        match self {
            Self::HalfHour => 30 * MINUTE,
            Self::EightHours => 8 * 60 * MINUTE,
            Self::Week => 7 * 24 * 60 * MINUTE,
            Self::Month => 30 * 24 * 60 * MINUTE,
        }
    }

    /// The name shown in the settings, in the active language.
    pub fn label(self) -> &'static str {
        let t = text();
        match self {
            Self::HalfHour => t.minutes_30,
            Self::EightHours => t.hours_8,
            Self::Week => t.days_7,
            Self::Month => t.days_30,
        }
    }
}

/// What an entry holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    /// One web address alone.
    Link,
}

/// One copy, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clip {
    /// Unique in the history; a copy of the same text again gets a new one.
    pub id: u64,
    pub text: String,
    /// When it was copied, in milliseconds since the Unix epoch.
    pub copied_at: i64,
    /// The program that copied it (its executable's path), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
}

impl Clip {
    pub fn kind(&self) -> ClipKind {
        if is_link(&self.text) {
            ClipKind::Link
        } else {
            ClipKind::Text
        }
    }

    /// The first line that is not blank, with its runs of spaces
    /// collapsed, as the list shows it.
    pub fn title(&self) -> String {
        let line = self
            .text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default();
        let collapsed = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.chars().count() > TITLE_CHARS {
            let cut: String = collapsed.chars().take(TITLE_CHARS).collect();
            format!("{cut}…")
        } else {
            collapsed
        }
    }

    /// The program's name: its executable without folder and extension.
    pub fn app_name(&self) -> Option<&str> {
        self.app.as_deref().map(app_stem)
    }

    /// Characters, words and lines of the text.
    pub fn counts(&self) -> (usize, usize, usize) {
        (
            self.text.chars().count(),
            self.text.split_whitespace().count(),
            self.text.lines().count().max(1),
        )
    }

    /// The key of the entry in the launcher's results.
    pub fn result_id(&self) -> String {
        format!("clip:{}", self.id)
    }

    fn matches(&self, query: &Query<'_>) -> bool {
        if matcher::score(query, &self.title()).is_some() {
            return true;
        }
        let end = floor_char_boundary(&self.text, SEARCH_PREFIX);
        let start = self.text[..end].to_lowercase();
        query.terms.iter().all(|term| start.contains(term.as_str()))
    }
}

/// The largest index `<= max` that starts a character of `text`.
fn floor_char_boundary(text: &str, max: usize) -> usize {
    if max >= text.len() {
        return text.len();
    }
    (0..=max)
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0)
}

/// `C:\Program Files\KeePassXC\KeePassXC.exe` -> `KeePassXC`.
fn app_stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Whether `text` is one web address alone.
pub fn is_link(text: &str) -> bool {
    let text = text.trim();
    let lower = text.get(..8).unwrap_or(text).to_ascii_lowercase();
    text.len() <= 2048
        && !text.contains(char::is_whitespace)
        && (lower.starts_with("https://")
            || lower.starts_with("http://")
            || lower.starts_with("www."))
        && text.len() > lower.len().min(8)
}

/// A copy seen on the clipboard, before it is recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub text: String,
    /// The executable of the program that copied it, when known.
    pub app: Option<String>,
    /// Lumen copied it itself (an entry pasted again, a result copied).
    pub own: bool,
}

/// What may be recorded (from the `[clipboard]` table of `config.toml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub enabled: bool,
    pub retention: Retention,
    /// Executable names (without `.exe`) never recorded, lower case.
    pub ignore_apps: Vec<String>,
}

impl Policy {
    pub fn from_config(config: &ClipboardConfig) -> Self {
        Self {
            enabled: config.enabled,
            retention: config.retention,
            ignore_apps: config
                .ignore_apps
                .iter()
                .map(|a| app_stem(a.trim()).to_lowercase())
                .filter(|a| !a.is_empty())
                .collect(),
        }
    }

    fn ignores(&self, app: Option<&str>) -> bool {
        app.is_some_and(|app| {
            let stem = app_stem(app).to_lowercase();
            self.ignore_apps.contains(&stem)
        })
    }
}

/// A day heading of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Today,
    Yesterday,
    Earlier,
}

impl Day {
    pub fn title(self) -> &'static str {
        let t = text();
        match self {
            Self::Today => t.today,
            Self::Yesterday => t.yesterday,
            Self::Earlier => t.earlier,
        }
    }

    /// The heading of an entry copied at `at`, seen at `now`, in `zone`.
    pub fn of(at: i64, now: i64, zone: &TimeZone) -> Self {
        let date = |ms| {
            jiff::Timestamp::from_millisecond(ms)
                .ok()
                .map(|t| t.to_zoned_datetime(zone.clone()).date())
        };
        match (date(at), date(now)) {
            (Some(day), Some(today)) if day == today => Self::Today,
            (Some(day), Some(today)) if today.yesterday().ok() == Some(day) => Self::Yesterday,
            _ => Self::Earlier,
        }
    }
}

/// When an entry was copied, as the preview shows it: the time alone
/// today, the date and time otherwise.
pub fn format_copied_at(at: i64, now: i64, zone: &TimeZone) -> String {
    let Ok(stamp) = jiff::Timestamp::from_millisecond(at) else {
        return String::new();
    };
    let local = stamp.to_zoned_datetime(zone.clone());
    let (hour, minute) = (
        u8::try_from(local.hour()).unwrap_or(0),
        u8::try_from(local.minute()).unwrap_or(0),
    );
    match Day::of(at, now, zone) {
        Day::Today => format!("{} {}", text().today, i18n::format_time(hour, minute)),
        Day::Yesterday => format!("{} {}", text().yesterday, i18n::format_time(hour, minute)),
        Day::Earlier => i18n::format_datetime(
            u16::try_from(local.year()).unwrap_or(0),
            u8::try_from(local.month()).unwrap_or(1),
            u8::try_from(local.day()).unwrap_or(1),
            hour,
            minute,
        ),
    }
}

#[derive(Debug)]
struct Inner {
    /// Newest first.
    clips: Vec<Clip>,
    next_id: u64,
    policy: Policy,
}

/// The recorded copies, shared by the clipboard watcher (which adds) and
/// the launcher (which lists, pastes and deletes). Cheap to clone.
#[derive(Clone)]
pub struct ClipboardHistory {
    inner: Arc<RwLock<Inner>>,
    saver: Option<Sender<Vec<Clip>>>,
}

impl std::fmt::Debug for ClipboardHistory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipboardHistory").finish_non_exhaustive()
    }
}

impl Default for ClipboardHistory {
    /// An empty history kept in memory only, switched off.
    fn default() -> Self {
        Self::in_memory(Policy {
            enabled: false,
            retention: Retention::default(),
            ignore_apps: Vec::new(),
        })
    }
}

impl ClipboardHistory {
    /// A history that is never written to disk (tests, no data folder).
    pub fn in_memory(policy: Policy) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Inner {
                clips: Vec::new(),
                next_id: 1,
                policy,
            })),
            saver: None,
        }
    }

    /// Reads the history of `dir` (empty if missing or unreadable) and
    /// starts the thread that writes it back, encrypted by `protector`.
    pub fn load(dir: &Path, protector: Arc<dyn DataProtector>, policy: Policy, now: i64) -> Self {
        let path = dir.join(FILE_NAME);
        let clips = if policy.enabled {
            read(&path, protector.as_ref())
                .inspect_err(|err| log::warn!("clipboard history not read: {err}"))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let next_id = clips.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("clipboard-saver".into())
            .spawn(move || save_loop(&path, protector.as_ref(), &rx));
        if let Err(err) = &spawned {
            log::error!("cannot start the clipboard saver: {err}");
        }
        let history = Self {
            inner: Arc::new(RwLock::new(Inner {
                clips,
                next_id,
                policy,
            })),
            saver: spawned.ok().map(|_| tx),
        };
        // Drops what expired while Lumen was not running (or everything,
        // if the history was switched off meanwhile).
        history.prune(now, true);
        history
    }

    pub fn is_enabled(&self) -> bool {
        self.read().policy.enabled
    }

    /// Takes new settings. Switching the history off forgets every entry.
    pub fn set_policy(&self, policy: Policy, now: i64) {
        self.write().policy = policy;
        self.prune(now, false);
    }

    /// Records `captured` at `now`, unless the policy leaves it out.
    /// Copying again a text already recorded moves it to the top.
    /// Returns whether the history changed.
    pub fn record(&self, captured: Captured, now: i64) -> bool {
        let Captured { text, mut app, own } = captured;
        if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
            return false;
        }
        {
            let mut inner = self.write();
            if !inner.policy.enabled || inner.policy.ignores(app.as_deref()) {
                return false;
            }
            if let Some(pos) = inner.clips.iter().position(|c| c.text == text) {
                let old = inner.clips.remove(pos);
                // Pasting an entry again keeps the program it came from.
                if own {
                    app = old.app;
                }
            }
            let id = inner.next_id;
            inner.next_id += 1;
            inner.clips.insert(
                0,
                Clip {
                    id,
                    text,
                    copied_at: now,
                    app,
                },
            );
            inner.clips.truncate(MAX_CLIPS);
        }
        self.prune(now, true);
        true
    }

    /// The entries not yet expired that match `query` (all of them for a
    /// blank one), newest first.
    pub fn search(&self, query: &str, now: i64) -> Vec<Clip> {
        let inner = self.read();
        if !inner.policy.enabled {
            return Vec::new();
        }
        let oldest = now.saturating_sub(inner.policy.retention.millis());
        let query = Query::parse(query);
        inner
            .clips
            .iter()
            .filter(|c| c.copied_at >= oldest)
            .filter(|c| query.as_ref().is_none_or(|q| c.matches(q)))
            .cloned()
            .collect()
    }

    pub fn get(&self, id: u64) -> Option<Clip> {
        self.read().clips.iter().find(|c| c.id == id).cloned()
    }

    /// Deletes one entry.
    pub fn remove(&self, id: u64) -> bool {
        let removed = {
            let mut inner = self.write();
            let before = inner.clips.len();
            inner.clips.retain(|c| c.id != id);
            inner.clips.len() != before
        };
        if removed {
            self.save();
        }
        removed
    }

    /// Deletes every entry.
    pub fn clear(&self) {
        self.write().clips.clear();
        self.save();
    }

    pub fn len(&self) -> usize {
        self.read().clips.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drops the expired entries (all of them while switched off) and
    /// saves if that changed anything, or if `save` asks for it.
    fn prune(&self, now: i64, save: bool) {
        let changed = {
            let mut inner = self.write();
            let before = inner.clips.len();
            if inner.policy.enabled {
                let oldest = now.saturating_sub(inner.policy.retention.millis());
                inner.clips.retain(|c| c.copied_at >= oldest);
            } else {
                inner.clips.clear();
            }
            inner.clips.len() != before
        };
        if changed || save {
            self.save();
        }
    }

    fn save(&self) {
        if let Some(saver) = &self.saver {
            let _ = saver.send(self.read().clips.clone());
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Writes each list received, skipping those already replaced by a newer
/// one; the file is deleted when the list is empty.
fn save_loop(path: &Path, protector: &dyn DataProtector, rx: &Receiver<Vec<Clip>>) {
    while let Ok(mut clips) = rx.recv() {
        while let Ok(newer) = rx.try_recv() {
            clips = newer;
        }
        if let Err(err) = write(path, protector, &clips) {
            log::error!("clipboard history not saved: {err}");
        }
    }
}

fn io_error(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.to_owned(),
        source,
    }
}

fn read(path: &Path, protector: &dyn DataProtector) -> Result<Vec<Clip>> {
    let sealed = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(io_error(path, err)),
    };
    let json = protector.unprotect(&sealed)?;
    serde_json::from_slice(&json)
        .map_err(|err| Error::Platform(format!("{}: {err}", path.display())))
}

fn write(path: &Path, protector: &dyn DataProtector, clips: &[Clip]) -> Result<()> {
    if clips.is_empty() {
        return match std::fs::remove_file(path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(io_error(path, err)),
            _ => Ok(()),
        };
    }
    let json = serde_json::to_vec(clips).map_err(|err| Error::Platform(err.to_string()))?;
    let sealed = protector.protect(&json)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| io_error(dir, err))?;
    }
    let partial: PathBuf = path.with_extension("tmp");
    std::fs::write(&partial, sealed).map_err(|err| io_error(&partial, err))?;
    std::fs::rename(&partial, path).map_err(|err| io_error(path, err))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    const HOUR: i64 = 3_600_000;

    fn policy() -> Policy {
        Policy {
            enabled: true,
            retention: Retention::Week,
            ignore_apps: vec!["keepassxc".into()],
        }
    }

    fn copy(text: &str, app: Option<&str>) -> Captured {
        Captured {
            text: text.into(),
            app: app.map(Into::into),
            own: false,
        }
    }

    /// Reverses the bytes: enough to tell sealed from plain text.
    struct Reverse;

    impl DataProtector for Reverse {
        fn protect(&self, data: &[u8]) -> Result<Vec<u8>> {
            Ok(data.iter().rev().copied().collect())
        }

        fn unprotect(&self, data: &[u8]) -> Result<Vec<u8>> {
            self.protect(data)
        }
    }

    #[test]
    fn records_newest_first_and_moves_repeats_to_the_top() {
        let history = ClipboardHistory::in_memory(policy());
        assert!(history.record(copy("uno", None), 1));
        assert!(history.record(copy("due", None), 2));
        assert!(history.record(copy("uno", None), 3));
        let texts: Vec<_> = history.search("", 4).into_iter().map(|c| c.text).collect();
        assert_eq!(texts, ["uno", "due"]);
        // Pasted again from Lumen: still Word's.
        history.record(copy("due", Some("WINWORD.EXE")), 5);
        history.record(
            Captured {
                own: true,
                ..copy("due", Some("lumen.exe"))
            },
            6,
        );
        let top = &history.search("", 6)[0];
        assert_eq!(
            (top.text.as_str(), top.app_name()),
            ("due", Some("WINWORD"))
        );
    }

    #[test]
    fn leaves_out_blank_huge_ignored_and_everything_when_off() {
        let history = ClipboardHistory::in_memory(policy());
        assert!(!history.record(copy("  \n", None), 1));
        assert!(!history.record(copy(&"x".repeat(MAX_TEXT_BYTES + 1), None), 1));
        assert!(!history.record(
            copy(
                "password",
                Some(r"C:\Program Files\KeePassXC\KeePassXC.exe")
            ),
            1
        ));
        assert!(history.record(copy("ok", Some(r"C:\Windows\notepad.exe")), 1));
        history.set_policy(
            Policy {
                enabled: false,
                ..policy()
            },
            2,
        );
        assert!(history.is_empty(), "switching off forgets");
        assert!(!history.record(copy("later", None), 3));
    }

    #[test]
    fn expired_entries_are_neither_listed_nor_kept() {
        let history = ClipboardHistory::in_memory(Policy {
            retention: Retention::HalfHour,
            ..policy()
        });
        history.record(copy("old", None), 0);
        history.record(copy("new", None), HOUR);
        assert_eq!(history.search("", HOUR).len(), 1);
        assert_eq!(history.len(), 1);
    }

    #[test]
    fn keeps_at_most_the_limit() {
        let history = ClipboardHistory::in_memory(policy());
        for i in 0..=MAX_CLIPS {
            history.record(copy(&i.to_string(), None), 1);
        }
        assert_eq!(history.len(), MAX_CLIPS);
        assert!(history.search("0", 1).iter().all(|c| c.text != "0"));
    }

    #[test]
    fn searches_title_and_text() {
        let history = ClipboardHistory::in_memory(policy());
        history.record(copy("Lista della spesa\nlatte, uova", None), 1);
        history.record(copy("https://example.com/fattura", None), 2);
        let found = |q: &str| history.search(q, 3).len();
        assert_eq!(found("spesa"), 1);
        assert_eq!(found("uova"), 1);
        assert_eq!(found("LATTE uova"), 1);
        assert_eq!(found("fattura"), 1);
        assert_eq!(found("nulla"), 0);
    }

    #[test]
    fn titles_kinds_and_counts() {
        let clip = |text: &str| Clip {
            id: 1,
            text: text.into(),
            copied_at: 0,
            app: Some(r"C:\Apps\Code.exe".into()),
        };
        assert_eq!(clip("\n\n  ciao   mondo \nsotto").title(), "ciao mondo");
        assert_eq!(clip("x").app_name(), Some("Code"));
        assert_eq!(clip("https://lumen.app/a?b").kind(), ClipKind::Link);
        assert_eq!(clip("www.example.com").kind(), ClipKind::Link);
        for text in ["https://", "vedi https://a.it", "ciao"] {
            assert_eq!(clip(text).kind(), ClipKind::Text, "{text}");
        }
        assert_eq!(clip("due parole\nriga").counts(), (15, 3, 2));
        let long = clip(&"é".repeat(300)).title();
        assert_eq!(long.chars().count(), TITLE_CHARS + 1);
    }

    #[test]
    fn days_and_times_in_the_local_zone() {
        let _it = scoped(Lang::It);
        let zone = TimeZone::get("Europe/Rome").unwrap();
        // 2026-12-14 14:20 in Rome.
        let now = jiff::civil::date(2026, 12, 14)
            .at(14, 20, 0, 0)
            .to_zoned_datetime(zone.clone())
            .unwrap()
            .timestamp()
            .as_millisecond();
        assert_eq!(Day::of(now - HOUR, now, &zone), Day::Today);
        assert_eq!(Day::of(now - 15 * HOUR, now, &zone), Day::Yesterday);
        assert_eq!(Day::of(now - 48 * HOUR, now, &zone), Day::Earlier);
        assert_eq!(format_copied_at(now - HOUR, now, &zone), "Oggi 13:20");
        assert_eq!(format_copied_at(now - 15 * HOUR, now, &zone), "Ieri 23:20");
    }

    #[test]
    fn saved_encrypted_and_read_back() {
        let dir = std::env::temp_dir().join(format!("lumen-clip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let history = ClipboardHistory::load(&dir, Arc::new(Reverse), policy(), 1);
        history.record(copy("segreto", Some("app.exe")), 1);
        let path = dir.join(FILE_NAME);
        let mut sealed = Vec::new();
        for _ in 0..200 {
            sealed = std::fs::read(&path).unwrap_or_default();
            if !sealed.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!sealed.is_empty());
        assert!(!String::from_utf8_lossy(&sealed).contains("\"text\""));
        let again = ClipboardHistory::load(&dir, Arc::new(Reverse), policy(), 2);
        assert_eq!(again.search("", 2)[0].text, "segreto");
        assert!(again.record(copy("altro", None), 3));
        assert_eq!(again.search("", 3)[0].id, 2, "ids continue");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
