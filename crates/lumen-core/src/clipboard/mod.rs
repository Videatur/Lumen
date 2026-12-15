//! The clipboard history, like Spotlight's and Raycast's: the text, links,
//! pictures and files the user copies, kept for a chosen time (pinned
//! entries for good), searched and pasted again from the launcher.
//!
//! The platform layer watches the clipboard and hands each new copy to
//! [`ClipboardHistory::record`], which leaves out what must not be kept
//! (the history is off, the copy comes from an ignored program, it is
//! blank or too large). Entries are written to one file and pictures to
//! one file each, encrypted for the user by a [`DataProtector`], on a
//! thread of their own.

pub mod image;
mod text;

use std::collections::HashSet;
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

/// Most entries kept besides the pinned ones; the oldest go first.
pub const MAX_CLIPS: usize = 500;
/// Larger copies (a whole file's text) are not kept.
pub const MAX_TEXT_BYTES: usize = 256 * 1024;
/// Larger pictures (as PNG) are not kept.
pub const MAX_IMAGE_BYTES: usize = 24 * 1024 * 1024;
/// Only the start of an entry is searched, so typing stays instant.
const SEARCH_PREFIX: usize = 4096;
/// Longest title shown in the list.
const TITLE_CHARS: usize = 200;
/// The file of the history, in its folder.
const FILE_NAME: &str = "history.bin";
/// The extension of the pictures' files, in the same folder.
const IMAGE_EXTENSION: &str = "img";

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// FNV-1a: a stable fingerprint of a picture, to know it again.
fn fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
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

/// What an entry holds, as stored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stored {
    #[default]
    Text,
    /// A picture, kept in a file of its own.
    Image,
    /// Files copied in Explorer: their paths, one per line of the text.
    Files,
}

impl Stored {
    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if"
    )]
    fn is_text(&self) -> bool {
        *self == Self::Text
    }
}

/// What an entry holds, as shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    /// One web address alone.
    Link,
    Image,
    Files,
}

/// The kinds the list can be narrowed to (<kbd>Ctrl</kbd>+<kbd>P</kbd>,
/// like Raycast).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KindFilter {
    #[default]
    All,
    Text,
    Links,
    Images,
    Files,
}

impl KindFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Text,
        Self::Links,
        Self::Images,
        Self::Files,
    ];

    /// The next filter, back to all after the last.
    #[must_use]
    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    pub fn label(self) -> &'static str {
        let t = text();
        match self {
            Self::All => t.all,
            Self::Text => t.text,
            Self::Links => t.links,
            Self::Images => t.images,
            Self::Files => t.files,
        }
    }

    fn accepts(self, kind: ClipKind) -> bool {
        matches!(
            (self, kind),
            (Self::All, _)
                | (Self::Text, ClipKind::Text)
                | (Self::Links, ClipKind::Link)
                | (Self::Images, ClipKind::Image)
                | (Self::Files, ClipKind::Files)
        )
    }
}

/// A picture of the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
    /// Size of the PNG.
    pub bytes: u64,
    /// FNV-1a fingerprint of the PNG; names its file.
    pub hash: u64,
}

/// One copy, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clip {
    /// Unique in the history; a copy of the same thing again gets a new one.
    pub id: u64,
    /// The text; the paths of copied files, one per line; empty for a
    /// picture.
    pub text: String,
    /// When it was copied, in milliseconds since the Unix epoch.
    pub copied_at: i64,
    /// The program that copied it (its executable's path), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, rename = "kind", skip_serializing_if = "Stored::is_text")]
    pub stored: Stored,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageInfo>,
    /// Kept whatever its age, listed first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}

impl Clip {
    pub fn kind(&self) -> ClipKind {
        match self.stored {
            Stored::Image => ClipKind::Image,
            Stored::Files => ClipKind::Files,
            Stored::Text if is_link(&self.text) => ClipKind::Link,
            Stored::Text => ClipKind::Text,
        }
    }

    /// The paths of copied files.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        (self.stored == Stored::Files)
            .then(|| self.text.lines().filter(|l| !l.is_empty()))
            .into_iter()
            .flatten()
    }

    /// The name of the picture's file, in the history's folder.
    fn image_file(&self) -> Option<String> {
        self.image
            .map(|i| format!("{:016x}.{IMAGE_EXTENSION}", i.hash))
    }

    /// The key of the picture in the launcher's image caches.
    pub fn image_key(&self) -> Option<String> {
        self.image.map(|i| format!("clipimg:{:016x}", i.hash))
    }

    /// As the list shows it: the first line that is not blank (runs of
    /// spaces collapsed), "Image 1920×1080", or "report.pdf and 2 more".
    pub fn title(&self) -> String {
        let t = text();
        match self.stored {
            Stored::Image => {
                let (w, h) = self.image.map_or((0, 0), |i| (i.width, i.height));
                format!("{} {w}×{h}", t.image)
            }
            Stored::Files => {
                let mut files = self.files();
                let first = files.next().map_or("", file_name);
                match files.count() {
                    0 => first.to_owned(),
                    more => format!("{first} {}", i18n::fill(t.more_files, more)),
                }
            }
            Stored::Text => {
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

    /// The same content: copying it again moves the entry to the top.
    fn same_as(&self, other: &Self) -> bool {
        self.stored == other.stored
            && match self.stored {
                Stored::Image => self.image.map(|i| i.hash) == other.image.map(|i| i.hash),
                Stored::Text | Stored::Files => self.text == other.text,
            }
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

/// `C:\Docs\report.pdf` -> `report.pdf`.
fn file_name(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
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
    let name = file_name(path);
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

/// What a copy holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    /// Paths of files copied in Explorer.
    Files(Vec<String>),
    /// A picture, as PNG.
    Image {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
}

/// A copy seen on the clipboard, before it is recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    pub content: Content,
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
    /// Newest first, pinned or not.
    clips: Vec<Clip>,
    next_id: u64,
    policy: Policy,
    /// The last picture recorded, until its file is surely written; all
    /// pictures for a history kept in memory.
    images: Vec<(u64, Arc<[u8]>)>,
}

/// Work for the thread that writes the history.
enum Job {
    /// A picture's file, encrypted.
    Image(String, Arc<[u8]>),
    /// The list; the pictures it does not name any more are deleted.
    List(Vec<Clip>),
}

/// Where the history is kept on disk.
#[derive(Clone)]
struct Storage {
    dir: PathBuf,
    protector: Arc<dyn DataProtector>,
    jobs: Sender<Job>,
}

/// The recorded copies, shared by the clipboard watcher (which adds) and
/// the launcher (which lists, pastes, pins and deletes). Cheap to clone.
#[derive(Clone)]
pub struct ClipboardHistory {
    inner: Arc<RwLock<Inner>>,
    storage: Option<Storage>,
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
                images: Vec::new(),
            })),
            storage: None,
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
        let writer_dir = dir.to_owned();
        let writer_protector = protector.clone();
        let spawned = std::thread::Builder::new()
            .name("clipboard-saver".into())
            .spawn(move || save_loop(&writer_dir, writer_protector.as_ref(), &rx));
        if let Err(err) = &spawned {
            log::error!("cannot start the clipboard saver: {err}");
        }
        let history = Self {
            inner: Arc::new(RwLock::new(Inner {
                clips,
                next_id,
                policy,
                images: Vec::new(),
            })),
            storage: spawned.ok().map(|_| Storage {
                dir: dir.to_owned(),
                protector,
                jobs: tx,
            }),
        };
        // Drops what expired while Lumen was not running (or everything,
        // if the history was switched off meanwhile).
        history.prune(now, true);
        history
    }

    pub fn is_enabled(&self) -> bool {
        self.read().policy.enabled
    }

    /// Takes new settings. Switching the history off forgets every entry,
    /// pinned ones too.
    pub fn set_policy(&self, policy: Policy, now: i64) {
        self.write().policy = policy;
        self.prune(now, false);
    }

    /// Records `captured` at `now`, unless the policy leaves it out.
    /// Copying again something already recorded moves it to the top
    /// (pinned or not). Returns whether the history changed.
    pub fn record(&self, captured: Captured, now: i64) -> bool {
        let Captured {
            content,
            mut app,
            own,
        } = captured;
        let (stored, text, image, png) = match content {
            Content::Text(text) => {
                if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES {
                    return false;
                }
                (Stored::Text, text, None, None)
            }
            Content::Files(files) => {
                let files: Vec<String> = files.into_iter().filter(|f| !f.is_empty()).collect();
                if files.is_empty() {
                    return false;
                }
                (Stored::Files, files.join("\n"), None, None)
            }
            Content::Image { png, width, height } => {
                if png.is_empty() || png.len() > MAX_IMAGE_BYTES {
                    return false;
                }
                let info = ImageInfo {
                    width,
                    height,
                    bytes: png.len() as u64,
                    hash: fingerprint(&png),
                };
                (
                    Stored::Image,
                    String::new(),
                    Some(info),
                    Some(Arc::<[u8]>::from(png)),
                )
            }
        };
        let mut clip = Clip {
            id: 0,
            text,
            copied_at: now,
            app: None,
            stored,
            image,
            pinned: false,
        };
        {
            let mut inner = self.write();
            if !inner.policy.enabled || inner.policy.ignores(app.as_deref()) {
                return false;
            }
            if let Some(pos) = inner.clips.iter().position(|c| c.same_as(&clip)) {
                let old = inner.clips.remove(pos);
                clip.pinned = old.pinned;
                // Pasting an entry again keeps the program it came from.
                if own {
                    app = old.app;
                }
            }
            clip.app = app;
            clip.id = inner.next_id;
            inner.next_id += 1;
            if let (Some(info), Some(png)) = (clip.image, &png) {
                let keep = if self.storage.is_some() {
                    1
                } else {
                    usize::MAX
                };
                inner.images.retain(|(hash, _)| *hash != info.hash);
                inner.images.insert(0, (info.hash, png.clone()));
                inner.images.truncate(keep);
            }
            inner.clips.insert(0, clip.clone());
        }
        if let (Some(storage), Some(name), Some(png)) = (&self.storage, clip.image_file(), png) {
            let _ = storage.jobs.send(Job::Image(name, png));
        }
        self.prune(now, true);
        true
    }

    /// The entries not yet expired that match `query` (all of them for a
    /// blank one) and `filter`, newest first.
    pub fn search(&self, query: &str, filter: KindFilter, now: i64) -> Vec<Clip> {
        let inner = self.read();
        if !inner.policy.enabled {
            return Vec::new();
        }
        let oldest = now.saturating_sub(inner.policy.retention.millis());
        let query = Query::parse(query);
        inner
            .clips
            .iter()
            .filter(|c| c.pinned || c.copied_at >= oldest)
            .filter(|c| filter.accepts(c.kind()))
            .filter(|c| query.as_ref().is_none_or(|q| c.matches(q)))
            .cloned()
            .collect()
    }

    pub fn get(&self, id: u64) -> Option<Clip> {
        self.read().clips.iter().find(|c| c.id == id).cloned()
    }

    /// An entry holding the picture whose fingerprint is `hash`.
    pub fn find_image(&self, hash: u64) -> Option<Clip> {
        self.read()
            .clips
            .iter()
            .find(|c| c.image.is_some_and(|i| i.hash == hash))
            .cloned()
    }

    /// The PNG of a picture entry, read (and decrypted) from its file.
    pub fn image_png(&self, clip: &Clip) -> Option<Arc<[u8]>> {
        let info = clip.image?;
        if let Some((_, png)) = self.read().images.iter().find(|(h, _)| *h == info.hash) {
            return Some(png.clone());
        }
        let storage = self.storage.as_ref()?;
        let path = storage.dir.join(clip.image_file()?);
        let sealed = std::fs::read(&path)
            .inspect_err(|err| log::warn!("{}: {err}", path.display()))
            .ok()?;
        let png = storage
            .protector
            .unprotect(&sealed)
            .inspect_err(|err| log::warn!("{}: {err}", path.display()))
            .ok()?;
        Some(png.into())
    }

    /// Pins or unpins an entry; returns whether it is now pinned.
    pub fn toggle_pin(&self, id: u64) -> Option<bool> {
        let pinned = {
            let mut inner = self.write();
            let clip = inner.clips.iter_mut().find(|c| c.id == id)?;
            clip.pinned = !clip.pinned;
            clip.pinned
        };
        self.save();
        Some(pinned)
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

    /// Deletes every entry, pinned ones too.
    pub fn clear(&self) {
        {
            let mut inner = self.write();
            inner.clips.clear();
            inner.images.clear();
        }
        self.save();
    }

    pub fn len(&self) -> usize {
        self.read().clips.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drops the expired entries and those past [`MAX_CLIPS`] (pinned
    /// ones stay; all of them go while switched off), and saves if that
    /// changed anything, or if `save` asks for it.
    fn prune(&self, now: i64, save: bool) {
        let changed = {
            let mut inner = self.write();
            let before = inner.clips.len();
            if inner.policy.enabled {
                let oldest = now.saturating_sub(inner.policy.retention.millis());
                let mut kept = 0;
                inner.clips.retain(|c| {
                    if c.pinned {
                        return true;
                    }
                    kept += 1;
                    c.copied_at >= oldest && kept <= MAX_CLIPS
                });
            } else {
                inner.clips.clear();
                inner.images.clear();
            }
            let live: HashSet<u64> = inner
                .clips
                .iter()
                .filter_map(|c| c.image)
                .map(|i| i.hash)
                .collect();
            inner.images.retain(|(hash, _)| live.contains(hash));
            inner.clips.len() != before
        };
        if changed || save {
            self.save();
        }
    }

    fn save(&self) {
        if let Some(storage) = &self.storage {
            let _ = storage.jobs.send(Job::List(self.read().clips.clone()));
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Inner> {
        self.inner.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Inner> {
        self.inner.write().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Writes the pictures and lists received, skipping lists already
/// replaced by a newer one; the pictures no list names any more are
/// deleted, and the list's file when it is empty.
fn save_loop(dir: &Path, protector: &dyn DataProtector, rx: &Receiver<Job>) {
    let path = dir.join(FILE_NAME);
    while let Ok(first) = rx.recv() {
        let mut list = None;
        for job in std::iter::once(first).chain(rx.try_iter()) {
            match job {
                Job::Image(name, png) => {
                    if let Err(err) = write_sealed(&dir.join(name), protector, &png) {
                        log::error!("clipboard picture not saved: {err}");
                    }
                }
                Job::List(clips) => list = Some(clips),
            }
        }
        let Some(clips) = list else {
            continue;
        };
        if let Err(err) = write(&path, protector, &clips) {
            log::error!("clipboard history not saved: {err}");
        }
        remove_unused_images(dir, &clips);
    }
}

fn remove_unused_images(dir: &Path, clips: &[Clip]) {
    let used: HashSet<String> = clips.iter().filter_map(Clip::image_file).collect();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(&format!(".{IMAGE_EXTENSION}")) && !used.contains(&name) {
            let _ = std::fs::remove_file(entry.path());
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

/// Encrypts `data` into `path`, through a temporary file.
fn write_sealed(path: &Path, protector: &dyn DataProtector, data: &[u8]) -> Result<()> {
    let sealed = protector.protect(data)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| io_error(dir, err))?;
    }
    let partial: PathBuf = path.with_extension("tmp");
    std::fs::write(&partial, sealed).map_err(|err| io_error(&partial, err))?;
    std::fs::rename(&partial, path).map_err(|err| io_error(path, err))
}

fn write(path: &Path, protector: &dyn DataProtector, clips: &[Clip]) -> Result<()> {
    if clips.is_empty() {
        return match std::fs::remove_file(path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(io_error(path, err)),
            _ => Ok(()),
        };
    }
    let json = serde_json::to_vec(clips).map_err(|err| Error::Platform(err.to_string()))?;
    write_sealed(path, protector, &json)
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
            content: Content::Text(text.into()),
            app: app.map(Into::into),
            own: false,
        }
    }

    fn picture(png: &[u8]) -> Captured {
        Captured {
            content: Content::Image {
                png: png.to_vec(),
                width: 4,
                height: 3,
            },
            app: None,
            own: false,
        }
    }

    fn all(history: &ClipboardHistory, now: i64) -> Vec<Clip> {
        history.search("", KindFilter::All, now)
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
        let texts: Vec<_> = all(&history, 4).into_iter().map(|c| c.text).collect();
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
        let top = &all(&history, 6)[0];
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
        let no_files = Captured {
            content: Content::Files(vec![String::new()]),
            ..copy("", None)
        };
        assert!(!history.record(no_files, 1));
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
    fn expired_entries_are_neither_listed_nor_kept_unless_pinned() {
        let history = ClipboardHistory::in_memory(Policy {
            retention: Retention::HalfHour,
            ..policy()
        });
        history.record(copy("old", None), 0);
        history.record(copy("kept", None), 0);
        let kept = all(&history, 0)[0].id;
        assert_eq!(history.toggle_pin(kept), Some(true));
        history.record(copy("new", None), HOUR);
        let texts: Vec<_> = all(&history, HOUR).into_iter().map(|c| c.text).collect();
        assert_eq!(texts, ["new", "kept"]);
        assert_eq!(history.len(), 2);
        // Copied again: still pinned, now on top.
        history.record(copy("kept", None), HOUR + 1);
        assert!(all(&history, HOUR + 1)[0].pinned);
    }

    #[test]
    fn keeps_at_most_the_limit_besides_the_pinned() {
        let history = ClipboardHistory::in_memory(policy());
        history.record(copy("pinned", None), 1);
        history.toggle_pin(all(&history, 1)[0].id);
        for i in 0..=MAX_CLIPS {
            history.record(copy(&i.to_string(), None), 1);
        }
        assert_eq!(history.len(), MAX_CLIPS + 1);
        let texts: Vec<_> = all(&history, 1).into_iter().map(|c| c.text).collect();
        assert!(!texts.contains(&"0".to_owned()));
        assert!(texts.contains(&"pinned".to_owned()));
    }

    #[test]
    fn searches_title_and_text_and_filters_kinds() {
        let _it = scoped(Lang::It);
        let history = ClipboardHistory::in_memory(policy());
        history.record(copy("Lista della spesa\nlatte, uova", None), 1);
        history.record(copy("https://example.com/fattura", None), 2);
        history.record(picture(b"png-1"), 3);
        let files = Captured {
            content: Content::Files(vec![
                r"C:\Docs\report.pdf".into(),
                r"C:\Docs\foto.jpg".into(),
            ]),
            ..copy("", None)
        };
        history.record(files, 4);
        let found = |q: &str, f: KindFilter| history.search(q, f, 5).len();
        assert_eq!(found("spesa", KindFilter::All), 1);
        assert_eq!(found("uova", KindFilter::All), 1);
        assert_eq!(found("LATTE uova", KindFilter::All), 1);
        assert_eq!(found("fattura", KindFilter::All), 1);
        assert_eq!(found("nulla", KindFilter::All), 0);
        assert_eq!(found("immagine", KindFilter::All), 1);
        assert_eq!(found("foto", KindFilter::All), 1, "every file is searched");
        assert_eq!(found("", KindFilter::Text), 1);
        assert_eq!(found("", KindFilter::Links), 1);
        assert_eq!(found("", KindFilter::Images), 1);
        assert_eq!(found("", KindFilter::Files), 1);
        assert_eq!(KindFilter::Files.next(), KindFilter::All);
    }

    #[test]
    fn titles_kinds_and_counts() {
        let _it = scoped(Lang::It);
        let clip = |text: &str| Clip {
            id: 1,
            text: text.into(),
            copied_at: 0,
            app: Some(r"C:\Apps\Code.exe".into()),
            stored: Stored::Text,
            image: None,
            pinned: false,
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
        let files = Clip {
            stored: Stored::Files,
            ..clip("C:\\a\\uno.txt\nC:\\b\\due.txt\nC:\\c\\")
        };
        assert_eq!(files.title(), "uno.txt e altri 2");
        assert_eq!(files.kind(), ClipKind::Files);
        assert_eq!(files.files().count(), 3);
        let image = Clip {
            stored: Stored::Image,
            image: Some(ImageInfo {
                width: 1920,
                height: 1080,
                bytes: 10,
                hash: 255,
            }),
            ..clip("")
        };
        assert_eq!(image.title(), "Immagine 1920×1080");
        assert_eq!(
            image.image_key().as_deref(),
            Some("clipimg:00000000000000ff")
        );
    }

    #[test]
    fn the_same_picture_is_kept_once() {
        let history = ClipboardHistory::in_memory(policy());
        history.record(picture(b"a"), 1);
        history.record(copy("x", None), 2);
        history.record(picture(b"a"), 3);
        history.record(picture(b"b"), 4);
        let clips = all(&history, 4);
        assert_eq!(clips.len(), 3);
        assert_eq!(&*history.image_png(&clips[1]).unwrap(), b"a");
        assert!(!history.record(picture(&vec![0; MAX_IMAGE_BYTES + 1]), 5));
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

    fn wait_for(path: &Path, present: bool) -> Vec<u8> {
        for _ in 0..300 {
            match std::fs::read(path) {
                Ok(bytes) if present && !bytes.is_empty() => return bytes,
                Err(_) if !present => return Vec::new(),
                _ => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
        panic!("{} never became {present}", path.display());
    }

    #[test]
    fn saved_encrypted_and_read_back_with_pictures() {
        let dir = std::env::temp_dir().join(format!("lumen-clip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let history = ClipboardHistory::load(&dir, Arc::new(Reverse), policy(), 1);
        history.record(copy("segreto", Some("app.exe")), 1);
        history.record(picture(b"PNGDATA"), 2);
        let sealed = wait_for(&dir.join(FILE_NAME), true);
        assert!(!String::from_utf8_lossy(&sealed).contains("\"text\""));
        let picture_file = dir.join(all(&history, 2)[0].image_file().unwrap());
        assert_eq!(wait_for(&picture_file, true), b"ATADGNP", "sealed too");
        let again = ClipboardHistory::load(&dir, Arc::new(Reverse), policy(), 3);
        let clips = all(&again, 3);
        assert_eq!(clips[1].text, "segreto");
        assert_eq!(&*again.image_png(&clips[0]).unwrap(), b"PNGDATA");
        assert!(again.record(copy("altro", None), 3));
        assert_eq!(all(&again, 3)[0].id, 3, "ids continue");
        // Deleting the picture's entry deletes its file.
        again.remove(clips[0].id);
        wait_for(&picture_file, false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
