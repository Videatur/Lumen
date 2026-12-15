//! Notes: free text in Markdown, written in a floating window and found by
//! the launcher (like Raycast Notes).
//!
//! Every note is a Markdown file `<id>.md` in `%APPDATA%\Lumen\notes`, so
//! the notes stay readable outside `Lumen`; `notes.json` next to them keeps
//! what the files cannot: when each note was created, last opened and moved
//! to the "recently deleted" list. A `.md` file that the index does not know
//! (copied there by the user) is picked up as a new note.
//!
//! The store is shared between the search provider and the notes window;
//! writes go to one [`NotesSaver`] thread, in the order they were made.

mod format_text;
pub mod markdown;
mod text;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub use format_text::{FormatText, format_text};
pub use text::{NotesText, keyword_texts, of, text};

/// Deleted notes are kept this long in "recently deleted", in seconds.
pub const TRASH_DAYS: i64 = 30;
const TRASH_SECONDS: i64 = TRASH_DAYS * 24 * 60 * 60;
/// Longest title shown, in characters.
const TITLE_CHARS: usize = 80;

/// Seconds since the Unix epoch, now.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// A note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// File name without `.md`; also the result id (`note:<id>`).
    pub id: String,
    /// The Markdown text, with `\n` line ends.
    pub text: String,
    /// Seconds since the Unix epoch.
    pub created: i64,
    pub modified: i64,
    pub opened: i64,
    /// When it was moved to "recently deleted".
    pub deleted: Option<i64>,
}

impl Note {
    /// The result id, also used for frecency.
    pub fn result_id(&self) -> String {
        format!("note:{}", self.id)
    }

    /// The first line that is not blank, without Markdown heading marks;
    /// empty for an empty note.
    pub fn title(&self) -> String {
        let line = self.text.lines().map(str::trim).find(|l| !l.is_empty());
        let line = line.unwrap_or("");
        let line = line.trim_start_matches('#').trim_start();
        let line = strip_list_marker(line);
        line.chars().take(TITLE_CHARS).collect()
    }

    /// The title, or "Untitled note" in the active language.
    pub fn display_title(&self) -> String {
        let title = self.title();
        if title.is_empty() {
            text().untitled.to_owned()
        } else {
            title
        }
    }

    /// The first non-blank line after the title, for the result subtitle.
    pub fn excerpt(&self) -> String {
        self.text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .nth(1)
            .map_or("", |l| {
                strip_list_marker(l.trim_start_matches('#').trim_start())
            })
            .chars()
            .take(120)
            .collect()
    }

    /// Whether there is nothing in it but white space.
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// The note is in the "recently deleted" list.
    pub const fn is_deleted(&self) -> bool {
        self.deleted.is_some()
    }

    /// The number of words, as shown in the window's footer.
    pub fn word_count(&self) -> usize {
        self.text.split_whitespace().count()
    }
}

/// `- [ ] x`, `* x`, `1. x` → `x`.
fn strip_list_marker(line: &str) -> &str {
    let rest = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("+ "))
        .unwrap_or(line);
    let rest = rest
        .strip_prefix("[ ] ")
        .or_else(|| rest.strip_prefix("[x] "))
        .or_else(|| rest.strip_prefix("[X] "))
        .unwrap_or(rest);
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0
        && let Some(after) = rest[digits..].strip_prefix(". ")
    {
        return after;
    }
    rest
}

/// One note in `notes.json`; the text is in its own file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    id: String,
    created: i64,
    modified: i64,
    opened: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deleted: Option<i64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    #[serde(default)]
    notes: Vec<Entry>,
}

impl From<&Note> for Entry {
    fn from(note: &Note) -> Self {
        Self {
            id: note.id.clone(),
            created: note.created,
            modified: note.modified,
            opened: note.opened,
            deleted: note.deleted,
        }
    }
}

const INDEX_FILE: &str = "notes.json";

/// Whether `id` can be a file name of ours: letters, digits, `-` and `_`.
fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Shared, swappable list of notes.
#[derive(Debug, Clone, Default)]
pub struct NoteStore(Arc<RwLock<Arc<[Note]>>>);

impl NoteStore {
    /// Reads the notes in `dir`, starting empty if there are none. Notes
    /// deleted more than [`TRASH_DAYS`] ago are left out (their files are
    /// removed by the next [`NotesSaver`] write of the index).
    pub fn load(dir: &Path) -> Self {
        let index: Index = match std::fs::read_to_string(dir.join(INDEX_FILE)) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                log::warn!("ignoring corrupt notes index in {}: {err}", dir.display());
                Index::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Index::default(),
            Err(err) => {
                log::warn!("cannot read the notes index in {}: {err}", dir.display());
                Index::default()
            }
        };
        let now = now();
        let mut notes = Vec::new();
        let mut known = HashSet::new();
        for entry in index.notes {
            if !is_valid_id(&entry.id) || !known.insert(entry.id.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(dir.join(format!("{}.md", entry.id))) else {
                continue; // removed by hand
            };
            notes.push(Note {
                text: normalize(&text),
                id: entry.id,
                created: entry.created,
                modified: entry.modified,
                opened: entry.opened,
                deleted: entry.deleted,
            });
        }
        // `.md` files the index does not know.
        if let Ok(files) = std::fs::read_dir(dir) {
            for file in files.flatten() {
                let path = file.path();
                let Some(id) = path
                    .extension()
                    .filter(|e| e.eq_ignore_ascii_case("md"))
                    .and_then(|_| path.file_stem())
                    .and_then(|s| s.to_str())
                else {
                    continue;
                };
                if !is_valid_id(id) || known.contains(id) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let modified = file
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(now, |d| i64::try_from(d.as_secs()).unwrap_or(now));
                known.insert(id.to_owned());
                notes.push(Note {
                    id: id.to_owned(),
                    text: normalize(&text),
                    created: modified,
                    modified,
                    opened: modified,
                    deleted: None,
                });
            }
        }
        notes.retain(|n| n.deleted.is_none_or(|at| now - at <= TRASH_SECONDS));
        let store = Self::default();
        store.replace(notes);
        store
    }

    /// The notes as they are now; later changes do not affect it.
    pub fn snapshot(&self) -> Arc<[Note]> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn replace(&self, notes: Vec<Note>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = notes.into();
    }

    /// Changes the list with `change`, which returns what to give back.
    fn modify<T>(&self, change: impl FnOnce(&mut Vec<Note>) -> T) -> T {
        let mut guard = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let mut notes = guard.to_vec();
        let result = change(&mut notes);
        *guard = notes.into();
        result
    }

    /// The note with this id, deleted or not.
    pub fn get(&self, id: &str) -> Option<Note> {
        self.snapshot().iter().find(|n| n.id == id).cloned()
    }

    /// The notes not deleted, the most recently changed first.
    pub fn active(&self) -> Vec<Note> {
        let mut notes: Vec<Note> = self
            .snapshot()
            .iter()
            .filter(|n| !n.is_deleted())
            .cloned()
            .collect();
        notes.sort_by(|a, b| b.modified.cmp(&a.modified).then(b.id.cmp(&a.id)));
        notes
    }

    /// The notes in "recently deleted", the most recently deleted first.
    pub fn deleted(&self) -> Vec<Note> {
        let mut notes: Vec<Note> = self
            .snapshot()
            .iter()
            .filter(|n| n.is_deleted())
            .cloned()
            .collect();
        notes.sort_by(|a, b| b.deleted.cmp(&a.deleted).then(b.id.cmp(&a.id)));
        notes
    }

    /// The note opened last that is not deleted.
    pub fn last_opened(&self) -> Option<Note> {
        self.snapshot()
            .iter()
            .filter(|n| !n.is_deleted())
            .max_by(|a, b| a.opened.cmp(&b.opened).then(a.modified.cmp(&b.modified)))
            .cloned()
    }

    /// Adds an empty note and returns it.
    pub fn create(&self, now: i64) -> Note {
        self.modify(|notes| {
            let mut id = new_id(now);
            let mut n = 1;
            while notes.iter().any(|note| note.id == id) {
                n += 1;
                id = format!("{}-{n}", new_id(now));
            }
            let note = Note {
                id,
                text: String::new(),
                created: now,
                modified: now,
                opened: now,
                deleted: None,
            };
            notes.push(note.clone());
            note
        })
    }

    /// Replaces the text of note `id`. Returns the note if it changed.
    pub fn set_text(&self, id: &str, text: &str, now: i64) -> Option<Note> {
        let text = normalize(text);
        self.modify(|notes| {
            let note = notes.iter_mut().find(|n| n.id == id)?;
            if note.text == text {
                return None;
            }
            note.text = text;
            note.modified = now;
            Some(note.clone())
        })
    }

    /// Records that note `id` was opened.
    pub fn mark_opened(&self, id: &str, now: i64) {
        self.modify(|notes| {
            if let Some(note) = notes.iter_mut().find(|n| n.id == id) {
                note.opened = now;
            }
        });
    }

    /// Moves note `id` to "recently deleted"; returns whether it was there.
    pub fn delete(&self, id: &str, now: i64) -> bool {
        self.modify(|notes| {
            notes
                .iter_mut()
                .find(|n| n.id == id && !n.is_deleted())
                .map(|note| note.deleted = Some(now))
                .is_some()
        })
    }

    /// Brings note `id` back from "recently deleted".
    pub fn restore(&self, id: &str, now: i64) -> bool {
        self.modify(|notes| {
            notes
                .iter_mut()
                .find(|n| n.id == id && n.is_deleted())
                .map(|note| {
                    note.deleted = None;
                    note.opened = now;
                })
                .is_some()
        })
    }

    /// Forgets note `id` for good; returns whether there was one.
    pub fn remove(&self, id: &str) -> bool {
        self.modify(|notes| {
            let before = notes.len();
            notes.retain(|n| n.id != id);
            notes.len() != before
        })
    }

    /// The notes of the launcher's list: not deleted nor blank, the most
    /// recently changed first; with a query, only those whose title or
    /// text matches it.
    pub fn listed(&self, query: &str) -> Vec<Note> {
        let query = crate::matcher::Query::parse(query);
        self.active()
            .into_iter()
            .filter(|n| !n.is_blank())
            .filter(|n| {
                query.as_ref().is_none_or(|q| {
                    crate::matcher::score(q, &n.title()).is_some() || text_matches(q, &n.text)
                })
            })
            .collect()
    }

    /// Finds the notes whose title (or, failing that, text) matches.
    pub fn search(&self, query: &crate::matcher::Query<'_>) -> Vec<(Note, u32)> {
        self.snapshot()
            .iter()
            .filter(|n| !n.is_deleted() && !n.is_blank())
            .filter_map(|note| {
                let score = crate::matcher::score(query, &note.title())
                    .or_else(|| text_matches(query, &note.text).then_some(1))?;
                Some((note.clone(), score))
            })
            .collect()
    }
}

/// Whether every word of the query is somewhere in `text`, ignoring case.
fn text_matches(query: &crate::matcher::Query<'_>, text: &str) -> bool {
    let haystack = text.to_lowercase();
    let words: Vec<String> = query
        .raw
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    !words.is_empty() && words.iter().all(|w| haystack.contains(w.as_str()))
}

/// `20261213-083055`: sortable and readable as a file name.
fn new_id(now: i64) -> String {
    let days = now.div_euclid(86_400);
    let secs = now.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

/// Year, month and day of a count of days since 1970-01-01 (proleptic
/// Gregorian calendar; Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// The UTC date and time of `unix_seconds` (where the time zone is unknown).
pub fn utc_time(unix_seconds: i64) -> Option<crate::preview::LocalTime> {
    let (y, m, d) = civil_from_days(unix_seconds.div_euclid(86_400));
    let secs = unix_seconds.rem_euclid(86_400);
    Some(crate::preview::LocalTime {
        year: u16::try_from(y).ok()?,
        month: u8::try_from(m).ok()?,
        day: u8::try_from(d).ok()?,
        hour: u8::try_from(secs / 3600).ok()?,
        minute: u8::try_from(secs % 3600 / 60).ok()?,
    })
}

/// Windows line ends become `\n`.
pub fn normalize(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Longest text taken from a selection into a new note, in characters.
pub const MAX_SELECTION_CHARS: usize = 100_000;

/// The text selected in another program as the body of a new note: line
/// ends made `\n`, NUL characters dropped, blank lines and spaces around
/// it trimmed, cut at [`MAX_SELECTION_CHARS`]. `None` when nothing but
/// white space is left.
pub fn selection_text(selected: &str) -> Option<String> {
    let text = normalize(selected).replace('\0', "");
    // Leading spaces of the first line are kept (indented code), whole
    // blank lines before it are not.
    let start = text
        .char_indices()
        .take_while(|&(_, c)| c.is_whitespace())
        .filter(|&(_, c)| c == '\n')
        .last()
        .map_or(0, |(i, _)| i + 1);
    let text = text[start..].trim_end();
    if text.trim_start().is_empty() {
        return None;
    }
    let end = text
        .char_indices()
        .nth(MAX_SELECTION_CHARS)
        .map_or(text.len(), |(i, _)| i);
    Some(text[..end].to_owned())
}

/// A change to write to disk.
#[derive(Debug)]
enum Job {
    /// Write the note's text, then the index.
    Note { note: Note, index: Vec<Note> },
    /// Write the index (a note was deleted, restored or opened).
    Index(Vec<Note>),
    /// Remove the note's file, then write the index.
    Remove { id: String, index: Vec<Note> },
}

/// Writes notes on a thread of its own, one change after the other, so a
/// later change can never be overwritten by an earlier one.
#[derive(Debug, Clone)]
pub struct NotesSaver {
    tx: mpsc::Sender<Job>,
    dir: PathBuf,
}

impl NotesSaver {
    /// Starts the thread that writes to `dir`.
    pub fn spawn(dir: PathBuf) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<Job>();
        let thread_dir = dir.clone();
        std::thread::Builder::new()
            .name("lumen-notes".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    if let Err(err) = write(&thread_dir, job) {
                        log::error!("cannot save the notes: {err}");
                    }
                }
            })
            .map_err(|e| Error::Platform(format!("cannot spawn the notes thread: {e}")))?;
        Ok(Self { tx, dir })
    }

    /// The folder the notes are written to.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Writes `note`'s text and the index of `store`.
    pub fn save_note(&self, note: Note, store: &NoteStore) {
        let index = store.snapshot().to_vec();
        let _ = self.tx.send(Job::Note { note, index });
    }

    /// Writes the index of `store`.
    pub fn save_index(&self, store: &NoteStore) {
        let _ = self.tx.send(Job::Index(store.snapshot().to_vec()));
    }

    /// Removes note `id`'s file and writes the index of `store`.
    pub fn remove(&self, id: String, store: &NoteStore) {
        let index = store.snapshot().to_vec();
        let _ = self.tx.send(Job::Remove { id, index });
    }
}

fn write(dir: &Path, job: Job) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let index = match job {
        Job::Note { note, index } => {
            write_atomically(&dir.join(format!("{}.md", note.id)), note.text.as_bytes())?;
            index
        }
        Job::Index(index) => index,
        Job::Remove { id, index } => {
            let path = dir.join(format!("{id}.md"));
            match std::fs::remove_file(&path) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                    return Err(Error::io(&path, err));
                }
                _ => {}
            }
            index
        }
    };
    // Notes deleted long ago go for good.
    let now = now();
    let (expired, kept): (Vec<&Note>, Vec<&Note>) = index
        .iter()
        .partition(|n| n.deleted.is_some_and(|at| now - at > TRASH_SECONDS));
    for note in expired {
        let _ = std::fs::remove_file(dir.join(format!("{}.md", note.id)));
    }
    let file = Index {
        notes: kept.into_iter().map(Entry::from).collect(),
    };
    let json = serde_json::to_string_pretty(&file).expect("the notes index always serializes");
    write_atomically(&dir.join(INDEX_FILE), json.as_bytes())
}

/// To a temporary file first, then renamed over.
fn write_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

/// Position and size of the notes window, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl WindowGeometry {
    /// Reads the saved geometry; `None` if missing or not usable.
    pub fn load(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let geometry: Self = serde_json::from_str(&text).ok()?;
        (geometry.width.is_finite()
            && geometry.height.is_finite()
            && geometry.x.is_finite()
            && geometry.y.is_finite()
            && geometry.width > 0.
            && geometry.height > 0.)
            .then_some(geometry)
    }

    /// Saves the geometry for the next time the window opens.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let json = serde_json::to_string(self).expect("geometry always serializes");
        write_atomically(path, json.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matcher::Query;

    #[test]
    fn selection_text_is_cleaned_up() {
        assert_eq!(
            selection_text("  \r\n\r\n  hello\r\nworld  \r\n\t"),
            Some("  hello\nworld".into())
        );
        assert_eq!(selection_text("a\rb\0c"), Some("a\nbc".into()));
        assert_eq!(selection_text(" \r\n\t "), None);
        assert_eq!(selection_text(""), None);
        let long = "è".repeat(MAX_SELECTION_CHARS + 10);
        assert_eq!(
            selection_text(&long).map(|t| t.chars().count()),
            Some(MAX_SELECTION_CHARS)
        );
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn titles_and_excerpts() {
        let note = |text: &str| Note {
            id: "a".into(),
            text: text.into(),
            created: 0,
            modified: 0,
            opened: 0,
            deleted: None,
        };
        assert_eq!(note("\n\n## Spesa  \n- latte\n- pane").title(), "Spesa");
        assert_eq!(note("## Spesa\n\n- [ ] latte").excerpt(), "latte");
        assert_eq!(note("1. primo").title(), "primo");
        assert_eq!(note("  \n ").title(), "");
        assert!(note(" \n").is_blank());
        assert_eq!(note("uno due\ntre").word_count(), 3);
    }

    #[test]
    fn ids_are_dates() {
        assert_eq!(new_id(0), "19700101-000000");
        // 2026-12-13 08:30:55 UTC
        assert_eq!(new_id(1_797_150_655), "20261213-083055");
        let store = NoteStore::default();
        let a = store.create(1_797_150_655);
        let b = store.create(1_797_150_655);
        assert_ne!(a.id, b.id);
        assert_eq!(b.id, "20261213-083055-2");
    }

    #[test]
    fn create_edit_delete_restore() {
        let store = NoteStore::default();
        let a = store.create(10);
        let b = store.create(20);
        assert!(store.set_text(&a.id, "Uno\r\ndue", 30).is_some());
        assert!(store.set_text(&a.id, "Uno\ndue", 31).is_none());
        assert_eq!(store.get(&a.id).unwrap().text, "Uno\ndue");
        assert_eq!(store.active()[0].id, a.id);
        store.mark_opened(&b.id, 40);
        assert_eq!(store.last_opened().unwrap().id, b.id);
        assert!(store.delete(&b.id, 50));
        assert!(!store.delete(&b.id, 51));
        assert_eq!(store.active().len(), 1);
        assert_eq!(store.deleted()[0].id, b.id);
        assert_eq!(store.last_opened().unwrap().id, a.id);
        assert!(store.restore(&b.id, 60));
        assert_eq!(store.last_opened().unwrap().id, b.id);
        assert!(store.remove(&b.id));
        assert!(store.get(&b.id).is_none());
    }

    #[test]
    fn search_by_title_then_text() {
        let store = NoteStore::default();
        let a = store.create(1);
        store.set_text(&a.id, "# Lista spesa\nlatte e pane", 2);
        let b = store.create(3);
        store.set_text(&b.id, "Riunione\nportare il pane", 4);
        let empty = store.create(5);
        let found = store.search(&Query::parse("spesa").unwrap());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0.id, a.id);
        let found = store.search(&Query::parse("pane").unwrap());
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|(n, _)| n.id != empty.id));
    }

    #[test]
    fn round_trips_through_disk() {
        let dir = temp_dir("disk");
        let store = NoteStore::default();
        let a = store.create(now());
        let a = store.set_text(&a.id, "# Titolo\ncorpo", now()).unwrap();
        let b = store.create(now());
        let b = store.set_text(&b.id, "via", now()).unwrap();
        let old = store.create(1);
        let old = store.set_text(&old.id, "vecchia", 1).unwrap();
        store.delete(&old.id, 1);
        write(
            &dir,
            Job::Note {
                note: a.clone(),
                index: store.snapshot().to_vec(),
            },
        )
        .unwrap();
        write(
            &dir,
            Job::Note {
                note: b.clone(),
                index: store.snapshot().to_vec(),
            },
        )
        .unwrap();
        write(
            &dir,
            Job::Note {
                note: old.clone(),
                index: store.snapshot().to_vec(),
            },
        )
        .unwrap();
        // The long-deleted note went for good with that write.
        assert!(!dir.join(format!("{}.md", old.id)).exists());
        // A file put there by hand becomes a note.
        std::fs::write(dir.join("a-mano.md"), "Scritta a mano\r\n").unwrap();
        std::fs::write(dir.join("not valid.md"), "x").unwrap();
        let loaded = NoteStore::load(&dir);
        assert_eq!(loaded.get(&a.id).unwrap().text, "# Titolo\ncorpo");
        assert_eq!(loaded.get(&b.id).unwrap().text, "via");
        assert_eq!(loaded.get("a-mano").unwrap().text, "Scritta a mano\n");
        assert!(loaded.get(&old.id).is_none());
        assert_eq!(loaded.snapshot().len(), 3);
        write(
            &dir,
            Job::Remove {
                id: b.id.clone(),
                index: {
                    loaded.remove(&b.id);
                    loaded.snapshot().to_vec()
                },
            },
        )
        .unwrap();
        assert!(NoteStore::load(&dir).get(&b.id).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saver_writes_in_order() {
        let dir = temp_dir("saver");
        let saver = NotesSaver::spawn(dir.clone()).unwrap();
        let store = NoteStore::default();
        let note = store.create(now());
        for i in 0..50 {
            let note = store.set_text(&note.id, &format!("v{i}"), now()).unwrap();
            saver.save_note(note, &store);
        }
        // The thread empties the queue before the files are read back.
        for _ in 0..200 {
            if NoteStore::load(&dir)
                .get(&note.id)
                .is_some_and(|n| n.text == "v49")
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(NoteStore::load(&dir).get(&note.id).unwrap().text, "v49");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn geometry_round_trip() {
        let dir = temp_dir("geometry");
        let path = dir.join("notes-window.json");
        let g = WindowGeometry {
            x: 10.,
            y: 20.,
            width: 400.,
            height: 500.,
        };
        g.save(&path).unwrap();
        assert_eq!(WindowGeometry::load(&path), Some(g));
        std::fs::write(&path, r#"{"x":0,"y":0,"width":0,"height":5}"#).unwrap();
        assert_eq!(WindowGeometry::load(&path), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn listed_filters_by_title_or_text_newest_first() {
        let store = NoteStore::default();
        let a = store.create(10);
        store.set_text(&a.id, "# Spesa\nlatte", 11);
        let b = store.create(20);
        store.set_text(&b.id, "Viaggio\nBarcellona", 30);
        let blank = store.create(40);
        let ids = |q: &str| {
            store
                .listed(q)
                .into_iter()
                .map(|n| n.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(""), [b.id.clone(), a.id.clone()]);
        assert_eq!(ids("latte"), std::slice::from_ref(&a.id));
        assert_eq!(ids("viag"), std::slice::from_ref(&b.id));
        assert!(!ids("").contains(&blank.id));
        store.delete(&a.id, 50);
        assert_eq!(ids(""), [b.id]);
    }
}
