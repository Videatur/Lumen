//! In-memory index of every file name on the indexed volumes, in the
//! spirit of *Everything*.
//!
//! The index is fed with [`IndexEvent`]s by a platform back-end (on
//! Windows: the NTFS master file table, then the USN change journal, or a
//! directory walk as fallback). It stores only names and parent links;
//! full paths are rebuilt on demand for the few results shown.
//!
//! Layout, chosen to keep memory low (see [`FileIndex::memory_stats`]):
//! - all lower-case names live in one contiguous arena separated by `\n`
//!   (a character Windows forbids in names); the original spelling is
//!   stored in a second arena only when it differs from the lower case,
//!   and for ASCII names only as a bitmask of the upper-case letters
//!   (one bit per character instead of a second copy);
//! - entries are 24-byte plain structs in one `Vec`;
//! - ids map to entries through a dense array per volume indexed by MFT
//!   record number (4 bytes per record) instead of a hash map;
//! - after the initial scan, excluded folders (`WinSxS`, temp, ...) are
//!   pruned and every buffer is shrunk to fit.
//!
//! A query scans the arena with SIMD substring search ([`memchr::memmem`])
//! for its rarest word (see `FileIndex::needle_offsets`), maps each hit back to its entry with a
//! cursor that only moves forward (hits and entries share the arena order, see
//! `FileIndex::entries_at`), and scores only those entries: a million names take a few ms.
//!
//! Before candidates are kept, each one gets a location tier from its
//! ancestors (see `Tier`): files in the user's own folders (Desktop,
//! Downloads, Documents, ...) beat system and tool folders even when
//! thousands of names there match as well.

pub mod mft;
pub mod protocol;
pub mod usn;

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::PathBuf;

use memchr::memmem;

use crate::file_date::DateRange;
use crate::file_filter::{FileFilter, FileKind, FileType, Filters, Hidden, Place};
use crate::matcher::{self, Query};
use crate::platform::FileHit;

/// Identifies a volume inside the index (0 = `A:` ... 25 = `Z:`).
pub type VolumeId = u8;

/// A change to apply to the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexEvent {
    /// Starts (or restarts) a volume: drops what is known about it and
    /// records the id of its root directory and its path (e.g. `C:\`).
    Volume {
        volume: VolumeId,
        root: u64,
        path: String,
    },
    /// Adds or updates (rename, move) a file or directory.
    Upsert {
        volume: VolumeId,
        id: u64,
        parent: u64,
        name: String,
        is_dir: bool,
        /// Last modification, in seconds since the Unix epoch; 0 when
        /// unknown, which keeps the time of an entry already indexed.
        modified: u32,
    },
    /// The modification times of a whole volume, by MFT record number
    /// (0 = unknown), sent after its names; they fill the entries whose
    /// time is still unknown.
    Times {
        volume: VolumeId,
        times: Vec<u32>,
    },
    /// The content of a file changed at `modified` (Unix seconds).
    Touch {
        volume: VolumeId,
        id: u64,
        modified: u32,
    },
    Remove {
        volume: VolumeId,
        id: u64,
    },
    /// The initial scan of the volume is complete.
    Ready {
        volume: VolumeId,
    },
}

const DIR: u8 = 1;
const DEAD: u8 = 2;
/// The original name equals the lower-case one; `name_start` is unused.
const SAME_CASE: u8 = 4;
/// ASCII name whose original spelling is the lower-case one with the
/// characters marked in a bitmask upper-cased; `name_start` points at the
/// mask (`lower_len.div_ceil(8)` bytes, bit `i % 8` of byte `i / 8` = char `i`).
const CASE_MASK: u8 = 8;
/// Directory depth limit when rebuilding paths; protects against cycles.
const MAX_DEPTH: usize = 128;
/// Results gathered before path filtering, per requested result.
/// Occurrences collected per word while looking for the rarest one of a
/// multi-word query; a word found more often is never worth choosing.
const RARE_TERM_LIMIT: usize = 16 * 1024;
const CANDIDATES_PER_RESULT: usize = 8;
/// NTFS file ids: low 48 bits = MFT record number, high 16 = sequence.
const RECORD_MASK: u64 = 0x0000_FFFF_FFFF_FFFF;
/// The sequence number follows the record number in an id.
const SEQUENCE_SHIFT: u32 = 48;
/// Bytes of the length stored before a name kept whole in `names`.
const LEN_PREFIX: usize = size_of::<u16>();

/// How much a buffer of `len` elements grows when full: doubling while
/// the first scan fills it, then a few percent at a time.
fn growth(len: usize, ready: bool) -> usize {
    if ready {
        len / 32 + 1024
    } else {
        len.max(1024)
    }
}

fn reserve<T>(buffer: &mut Vec<T>, additional: usize, ready: bool) {
    if buffer.capacity() - buffer.len() < additional {
        buffer.reserve_exact(additional + growth(buffer.len(), ready));
    }
}

/// Splits an id into record and sequence number; `None` for a record
/// beyond 32 bits, which NTFS never has (a corrupt id: it would ask for
/// a huge slot array).
fn split_id(id: u64) -> Option<(u32, u16)> {
    let record = u32::try_from(id & RECORD_MASK).ok()?;
    let sequence = u16::try_from(id >> SEQUENCE_SHIFT).ok()?;
    Some((record, sequence))
}

fn join_id(record: u32, sequence: u16) -> u64 {
    u64::from(record) | (u64::from(sequence) << SEQUENCE_SHIFT)
}

fn record_of(id: u64) -> Option<usize> {
    usize::try_from(split_id(id)?.0).ok()
}

/// Approximate heap usage of the index.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemoryStats {
    pub files: usize,
    pub names: usize,
    pub lower_names: usize,
    pub entries: usize,
    pub id_slots: usize,
    pub times: usize,
}

impl MemoryStats {
    /// Total bytes.
    pub fn total(&self) -> usize {
        self.names + self.lower_names + self.entries + self.id_slots + self.times
    }
}

impl std::fmt::Display for MemoryStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        #[allow(clippy::cast_precision_loss, reason = "display only")]
        let mb = |b: usize| b as f64 / (1024.0 * 1024.0);
        write!(
            f,
            "{} files, {:.1} MB ({} B/file): lower-case names {:.1} MB, original names {:.1} MB, entries {:.1} MB, id slots {:.1} MB, times {:.1} MB",
            self.files,
            mb(self.total()),
            self.total().checked_div(self.files).unwrap_or(0),
            mb(self.lower_names),
            mb(self.names),
            mb(self.entries),
            mb(self.id_slots),
            mb(self.times),
        )
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    /// The ids of the entry and of its parent, split (see [`split_id`])
    /// so that they take 12 bytes instead of 16.
    record: u32,
    parent_record: u32,
    sequence: u16,
    parent_sequence: u16,
    lower_start: u32,
    name_start: u32,
    lower_len: u16,
    volume: VolumeId,
    flags: u8,
}

// Half a million entries and more: every byte here costs half a megabyte.
const _: () = assert!(size_of::<Entry>() == 24);

impl Entry {
    fn id(&self) -> u64 {
        join_id(self.record, self.sequence)
    }

    fn parent(&self) -> u64 {
        join_id(self.parent_record, self.parent_sequence)
    }
}

/// Bytes `entry` takes in the `names` arena: a bitmask, or a length and
/// the name (0 for [`SAME_CASE`]).
fn stored_len(entry: &Entry, names: &[u8]) -> usize {
    if entry.flags & SAME_CASE != 0 {
        0
    } else if entry.flags & CASE_MASK != 0 {
        usize::from(entry.lower_len).div_ceil(8)
    } else {
        let start = entry.name_start as usize;
        LEN_PREFIX + usize::from(u16::from_le_bytes([names[start], names[start + 1]]))
    }
}

#[derive(Debug, Clone, Default)]
struct Volume {
    root: u64,
    path: String,
    ready: bool,
    /// MFT record number → entry index + 1 (0 = none).
    slots: Vec<u32>,
}

/// The file-name index. Not thread-safe by itself: wrap it in a `RwLock`.
#[derive(Debug, Default)]
pub struct FileIndex {
    lower: String,
    /// Original spellings and case bitmasks (see [`CASE_MASK`]).
    names: Vec<u8>,
    entries: Vec<Entry>,
    /// Last modification of each entry (same index), in Unix seconds;
    /// 0 when unknown. Kept apart: most searches never read it.
    modified: Vec<u32>,
    volumes: HashMap<VolumeId, Volume>,
    dead: usize,
    /// Lower-case path fragments that hide a result, e.g. `\$recycle.bin\`.
    exclude: Vec<String>,
    /// Lower-case absolute paths of the user's own folders, without a
    /// trailing separator.
    user_roots: Vec<String>,
    /// `user_roots` resolved to directory entries once the scan is done.
    user_dirs: Vec<(VolumeId, u64)>,
}

/// Where a result lives; decides how far it is pushed up or down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tier {
    /// Under a system or tool folder that cannot be hidden (`Windows`
    /// below the root of a drive, ...).
    System,
    Normal,
    /// Under one of the user's folders (Desktop, Downloads, Documents, ...).
    User,
    /// Under a system or tool folder the settings can hide (`AppData`,
    /// `Program Files`, `.git`, ...); ranked like [`Self::System`].
    Hideable(Place),
}

impl Tier {
    /// Memo encoding; 0 means "not visited".
    const fn encode(self) -> u8 {
        match self {
            Self::System => 1,
            Self::Normal => 2,
            Self::User => 3,
            Self::Hideable(Place::SystemFolders) => 4,
            Self::Hideable(Place::ProgramFiles) => 5,
            Self::Hideable(Place::DevFolders) => 6,
        }
    }

    const fn decode(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::System),
            2 => Some(Self::Normal),
            3 => Some(Self::User),
            4 => Some(Self::Hideable(Place::SystemFolders)),
            5 => Some(Self::Hideable(Place::ProgramFiles)),
            6 => Some(Self::Hideable(Place::DevFolders)),
            _ => None,
        }
    }

    fn apply(self, score: u32) -> u32 {
        match self {
            Self::User => score.saturating_add(USER_BONUS),
            Self::Normal => score,
            Self::System | Self::Hideable(_) => score.saturating_sub(SYSTEM_MALUS).max(1),
        }
    }
}

/// More than any name-score gap between a good and a great match. The
/// largest bonus a file gets for where it is: the top hit offsets it for
/// apps, so the two compete on the name alone.
pub(crate) const USER_BONUS: u32 = 400;
const SYSTEM_MALUS: u32 = 300;
/// Folder names whose content users rarely look for.
const SYSTEM_DIRS: [&str; 10] = [
    "appdata",
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "node_modules",
    ".git",
    "target",
    ".cache",
];
/// The user folders, recognised by name inside `Users\<name>` when their
/// real location is unknown.
const USER_DIRS: [&str; 6] = [
    "desktop",
    "downloads",
    "documents",
    "pictures",
    "music",
    "videos",
];

impl FileIndex {
    /// An empty index that will hide paths containing one of `exclude`
    /// (compared case-insensitively).
    pub fn new(exclude: &[String]) -> Self {
        Self {
            exclude: exclude.iter().map(|e| e.to_lowercase()).collect(),
            ..Self::default()
        }
    }

    /// Sets the user's own folders (Desktop, Downloads, ...), whose
    /// content is ranked first. Call before or after the scan.
    pub fn set_user_roots(&mut self, roots: &[String]) {
        self.user_roots = roots
            .iter()
            .map(|r| r.trim_end_matches('\\').to_lowercase())
            .filter(|r| !r.is_empty())
            .collect();
        if self.is_ready() {
            self.resolve_user_roots();
        }
    }

    /// Maps `user_roots` to directory entries: only directories named
    /// like a root's last component have their path rebuilt.
    fn resolve_user_roots(&mut self) {
        let names: Vec<&str> = self
            .user_roots
            .iter()
            .filter_map(|r| r.rsplit('\\').next())
            .collect();
        let mut found = Vec::new();
        for entry in &self.entries {
            if entry.flags & (DIR | DEAD) != DIR || !names.contains(&self.lower_name(entry)) {
                continue;
            }
            if let Some(path) = self.path_of(entry)
                && self.user_roots.contains(&path.to_lowercase())
            {
                found.push((entry.volume, entry.id()));
            }
        }
        if found.len() < self.user_roots.len() {
            log::debug!(
                "file index: {} of {} user folders found",
                found.len(),
                self.user_roots.len()
            );
        }
        self.user_dirs = found;
    }

    /// The tier of everything inside the directory `index`.
    fn dir_tier(&self, index: usize) -> Option<Tier> {
        let entry = &self.entries[index];
        if self.user_dirs.contains(&(entry.volume, entry.id())) {
            return Some(Tier::User);
        }
        let name = self.lower_name(entry);
        let at_root = self
            .volumes
            .get(&entry.volume)
            .is_some_and(|v| v.root == entry.parent());
        if let Some(place) = Place::of_dir(name, at_root) {
            return Some(Tier::Hideable(place));
        }
        if SYSTEM_DIRS.contains(&name) {
            return Some(Tier::System);
        }
        // Fallback: `Users\<someone>\Downloads` and the like.
        if USER_DIRS.contains(&name) {
            let profile = self.lookup(entry.volume, entry.parent())?;
            let users = self.lookup(entry.volume, self.entries[profile].parent())?;
            if self.lower_name(&self.entries[users]) == "users" {
                return Some(Tier::User);
            }
        }
        None
    }

    /// Tier of an entry from its nearest classified ancestor. `memo` holds,
    /// per entry index, the tier of the content of directories already
    /// visited in this search (see [`Tier::encode`]), so shared ancestors
    /// are walked once. It is allocated on first use.
    fn tier_of(&self, entry: &Entry, memo: &mut Vec<u8>) -> Tier {
        if memo.is_empty() {
            memo.resize(self.entries.len(), 0);
        }
        let mut chain: Vec<usize> = Vec::new();
        let mut current = self.lookup(entry.volume, entry.parent());
        let mut tier = Tier::Normal;
        while let Some(index) = current {
            if let Some(known) = Tier::decode(memo[index]) {
                tier = known;
                break;
            }
            chain.push(index);
            if let Some(found) = self.dir_tier(index) {
                tier = found;
                break;
            }
            if chain.len() > MAX_DEPTH {
                break;
            }
            let dir = &self.entries[index];
            current = self.lookup(dir.volume, dir.parent());
        }
        for index in chain {
            memo[index] = tier.encode();
        }
        tier
    }

    /// Number of live files and directories.
    pub fn len(&self) -> usize {
        self.entries.len() - self.dead
    }

    /// No file is indexed yet.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// True once every known volume finished its initial scan.
    pub fn is_ready(&self) -> bool {
        !self.volumes.is_empty() && self.volumes.values().all(|v| v.ready)
    }

    /// Applies one event of the indexer: a new volume, a file created,
    /// renamed or deleted, or the end of a volume's initial scan.
    pub fn apply(&mut self, event: IndexEvent) {
        match event {
            IndexEvent::Volume { volume, root, path } => {
                if self.volumes.contains_key(&volume) {
                    self.drop_volume(volume);
                }
                self.volumes.insert(
                    volume,
                    Volume {
                        root,
                        path,
                        ..Volume::default()
                    },
                );
            }
            IndexEvent::Upsert {
                volume,
                id,
                parent,
                name,
                is_dir,
                modified,
            } => self.upsert(volume, id, parent, &name, is_dir, modified),
            IndexEvent::Times { volume, times } => {
                for (entry, modified) in self.entries.iter().zip(&mut self.modified) {
                    if entry.volume == volume
                        && *modified == 0
                        && let Some(&time) = times.get(entry.record as usize)
                    {
                        *modified = time;
                    }
                }
            }
            IndexEvent::Touch {
                volume,
                id,
                modified,
            } => {
                if let Some(index) = self.lookup(volume, id) {
                    self.modified[index] = modified;
                }
            }
            IndexEvent::Remove { volume, id } => {
                if let Some(index) = self.lookup(volume, id) {
                    self.set_slot(volume, id, 0);
                    self.kill(index);
                }
            }
            IndexEvent::Ready { volume } => {
                if let Some(v) = self.volumes.get_mut(&volume) {
                    v.ready = true;
                }
                if self.is_ready() {
                    self.prune_excluded();
                    self.compact();
                    self.resolve_user_roots();
                }
            }
        }
        if self.dead > 100_000 && self.dead > self.entries.len() / 2 {
            self.compact();
        }
    }

    fn lookup(&self, volume: VolumeId, id: u64) -> Option<usize> {
        let slot = *self.volumes.get(&volume)?.slots.get(record_of(id)?)?;
        let index = (slot as usize).checked_sub(1)?;
        // The full id (with sequence number) must match: a reused MFT
        // record is a different file.
        (self.entries.get(index)?.id() == id).then_some(index)
    }

    fn set_slot(&mut self, volume: VolumeId, id: u64, value: u32) {
        let (Some(v), Some(record)) = (self.volumes.get_mut(&volume), record_of(id)) else {
            return;
        };
        if record >= v.slots.len() {
            if value == 0 {
                return;
            }
            let needed = record + 1 - v.slots.len();
            if v.slots.capacity() - v.slots.len() < needed {
                v.slots
                    .reserve_exact(needed + growth(v.slots.len(), v.ready));
            }
            v.slots.resize(record + 1, 0);
        }
        v.slots[record] = value;
    }

    fn upsert(
        &mut self,
        volume: VolumeId,
        id: u64,
        parent: u64,
        name: &str,
        is_dir: bool,
        mut modified: u32,
    ) {
        if name.is_empty()
            || name.contains('\n')
            || name.len() > usize::from(u16::MAX)
            || !self.volumes.contains_key(&volume)
        {
            return;
        }
        let (Some((record, sequence)), Some((parent_record, parent_sequence))) =
            (split_id(id), split_id(parent))
        else {
            return;
        };
        if let Some(index) = self.lookup(volume, id) {
            if modified == 0 {
                modified = self.modified[index];
            }
            let old = self.entries[index];
            if old.parent() == parent
                && *self.name(&old) == *name
                && (old.flags & DIR != 0) == is_dir
            {
                self.modified[index] = modified;
                return;
            }
            self.kill(index);
        }
        let lower = name.to_lowercase();
        let same_case = lower == name;
        let (Ok(lower_start), Ok(name_start), Ok(lower_len), Ok(name_len), Ok(slot)) = (
            u32::try_from(self.lower.len()),
            u32::try_from(self.names.len()),
            u16::try_from(lower.len()),
            u16::try_from(name.len()), // checked above
            u32::try_from(self.entries.len() + 1),
        ) else {
            log::warn!("file index is full, ignoring {name}");
            return;
        };
        // Vec's doubling would, after the scan, waste up to half of each
        // buffer for the first new file: grow by small steps once ready.
        let ready = self.is_ready();
        if self.lower.capacity() - self.lower.len() < lower.len() + 1 {
            self.lower
                .reserve_exact(lower.len() + 1 + growth(self.lower.len(), ready));
        }
        self.lower.push_str(&lower);
        self.lower.push('\n');
        let masked = !same_case && name.is_ascii();
        if masked {
            let mut mask = vec![0u8; name.len().div_ceil(8)];
            for (i, byte) in name.bytes().enumerate() {
                if byte.is_ascii_uppercase() {
                    mask[i / 8] |= 1 << (i % 8);
                }
            }
            reserve(&mut self.names, mask.len(), ready);
            self.names.extend_from_slice(&mask);
        } else if !same_case {
            reserve(&mut self.names, LEN_PREFIX + name.len(), ready);
            self.names.extend_from_slice(&name_len.to_le_bytes());
            self.names.extend_from_slice(name.as_bytes());
        }
        if self.entries.len() == self.entries.capacity() {
            self.entries
                .reserve_exact(growth(self.entries.len(), ready));
        }
        if self.modified.len() == self.modified.capacity() {
            self.modified
                .reserve_exact(growth(self.modified.len(), ready));
        }
        let mut flags = if is_dir { DIR } else { 0 };
        if same_case {
            flags |= SAME_CASE;
        } else if masked {
            flags |= CASE_MASK;
        }
        self.entries.push(Entry {
            record,
            parent_record,
            sequence,
            parent_sequence,
            lower_start,
            name_start,
            lower_len,
            volume,
            flags,
        });
        self.modified.push(modified);
        self.set_slot(volume, id, slot);
    }

    fn kill(&mut self, index: usize) {
        let entry = &mut self.entries[index];
        if entry.flags & DEAD == 0 {
            entry.flags |= DEAD;
            self.dead += 1;
        }
    }

    fn drop_volume(&mut self, volume: VolumeId) {
        for index in 0..self.entries.len() {
            if self.entries[index].volume == volume {
                self.kill(index);
            }
        }
        self.volumes.remove(&volume);
    }

    /// Drops everything below an excluded folder (`WinSxS`, temp, ...):
    /// such results are never shown, so they need not use memory.
    /// Later insertions there are still filtered at search time.
    fn prune_excluded(&mut self) {
        if self.exclude.is_empty() {
            return;
        }
        // 0 = unknown, 1 = keep, 2 = excluded; per entry, memoised.
        let mut state = vec![0u8; self.entries.len()];
        let mut chain = Vec::new();
        for start in 0..self.entries.len() {
            if self.entries[start].flags & DEAD != 0 || state[start] != 0 {
                continue;
            }
            // Walk up until an entry with a known state or the root.
            chain.clear();
            let mut current = Some(start);
            let mut verdict = 1u8;
            while let Some(index) = current {
                if state[index] != 0 {
                    verdict = state[index];
                    break;
                }
                chain.push(index);
                let entry = self.entries[index];
                if entry.flags & DIR != 0 && self.is_excluded_dir(&entry) {
                    verdict = 2;
                    break;
                }
                current = self.lookup(entry.volume, entry.parent());
                if chain.len() > MAX_DEPTH {
                    break;
                }
            }
            for &index in &chain {
                state[index] = verdict;
            }
        }
        let pruned = (0..self.entries.len()).filter(|&i| state[i] == 2).count();
        for (index, s) in state.into_iter().enumerate() {
            if s == 2 {
                self.kill(index);
            }
        }
        if pruned > 0 {
            log::info!("file index: {pruned} entries in excluded folders dropped");
        }
    }

    fn is_excluded_dir(&self, entry: &Entry) -> bool {
        // Only directories whose name appears in a pattern can match, so
        // most paths are never built.
        let lower = self.lower_name(entry);
        if !self.exclude.iter().any(|e| e.contains(lower)) {
            return false;
        }
        self.path_of(entry).is_some_and(|path| {
            let path = format!("{}\\", path.to_lowercase());
            self.exclude.iter().any(|e| path.contains(e.as_str()))
        })
    }

    /// Rewrites the arenas without dead entries, in place, and shrinks
    /// every buffer.
    ///
    /// Entries are stored in arena order, so each live name moves to an
    /// offset at or before its old one: the arenas and the entry list are
    /// compacted where they are, without building a second index next to
    /// the first (which used to double the memory peak after the scan).
    fn compact(&mut self) {
        for volume in self.volumes.values_mut() {
            volume.slots.fill(0);
        }
        let mut lower = std::mem::take(&mut self.lower).into_bytes();
        let mut names = std::mem::take(&mut self.names);
        let (mut lower_end, mut names_end, mut kept) = (0usize, 0usize, 0usize);
        for index in 0..self.entries.len() {
            let mut entry = self.entries[index];
            if entry.flags & DEAD != 0 {
                continue;
            }
            // Name plus its `\n` separator.
            let start = entry.lower_start as usize;
            let len = usize::from(entry.lower_len) + 1;
            lower.copy_within(start..start + len, lower_end);
            entry.lower_start = u32::try_from(lower_end).unwrap_or(u32::MAX);
            lower_end += len;
            if entry.flags & SAME_CASE == 0 {
                let start = entry.name_start as usize;
                let len = stored_len(&entry, &names);
                names.copy_within(start..start + len, names_end);
                entry.name_start = u32::try_from(names_end).unwrap_or(u32::MAX);
                names_end += len;
            }
            self.entries[kept] = entry;
            self.modified[kept] = self.modified[index];
            kept += 1;
            self.set_slot(
                entry.volume,
                entry.id(),
                u32::try_from(kept).unwrap_or(u32::MAX),
            );
        }
        lower.truncate(lower_end);
        names.truncate(names_end);
        self.entries.truncate(kept);
        self.modified.truncate(kept);
        self.dead = 0;
        // Whole names (UTF-8 sequences between separators) were moved, so
        // the arena is still valid UTF-8.
        self.lower = String::from_utf8(lower).expect("whole names were moved");
        self.names = names;
        self.lower.shrink_to_fit();
        self.names.shrink_to_fit();
        self.entries.shrink_to_fit();
        self.modified.shrink_to_fit();
        for volume in self.volumes.values_mut() {
            volume.slots.shrink_to_fit();
        }
    }

    /// Memory used by the index, for the log.
    pub fn memory_stats(&self) -> MemoryStats {
        MemoryStats {
            files: self.len(),
            names: self.names.capacity(),
            lower_names: self.lower.capacity(),
            entries: self.entries.capacity() * size_of::<Entry>(),
            id_slots: self
                .volumes
                .values()
                .map(|v| v.slots.capacity() * size_of::<u32>())
                .sum(),
            times: self.modified.capacity() * size_of::<u32>(),
        }
    }

    /// The original spelling of an entry's name.
    fn name<'a>(&'a self, entry: &Entry) -> Cow<'a, str> {
        let lower = self.lower_name(entry);
        if entry.flags & SAME_CASE != 0 {
            return Cow::Borrowed(lower);
        }
        let start = entry.name_start as usize;
        let stored = &self.names[start..start + stored_len(entry, &self.names)];
        if entry.flags & CASE_MASK != 0 {
            let name = lower
                .bytes()
                .enumerate()
                .map(|(i, byte)| {
                    if stored[i / 8] & (1 << (i % 8)) != 0 {
                        char::from(byte.to_ascii_uppercase())
                    } else {
                        char::from(byte)
                    }
                })
                .collect();
            return Cow::Owned(name);
        }
        // Only whole `str`s are stored outside masks.
        Cow::Borrowed(std::str::from_utf8(&stored[LEN_PREFIX..]).unwrap_or(lower))
    }

    fn lower_name(&self, entry: &Entry) -> &str {
        let start = entry.lower_start as usize;
        &self.lower[start..start + usize::from(entry.lower_len)]
    }

    /// Rebuilds the absolute path of an entry; `None` if its ancestry is
    /// incomplete (e.g. a parent not yet scanned).
    fn path_of(&self, entry: &Entry) -> Option<String> {
        let volume = self.volumes.get(&entry.volume)?;
        let mut parts = vec![self.name(entry)];
        let mut parent = entry.parent();
        for _ in 0..MAX_DEPTH {
            if parent == volume.root {
                let mut path = volume.path.trim_end_matches('\\').to_owned();
                for part in parts.iter().rev() {
                    path.push('\\');
                    path.push_str(part);
                }
                return Some(path);
            }
            let ancestor = &self.entries[self.lookup(entry.volume, parent)?];
            parts.push(self.name(ancestor));
            parent = ancestor.parent();
        }
        None
    }

    /// Maps ascending arena offsets to the indices of their entries.
    ///
    /// Entries are stored in arena order, so a cursor that moves forward
    /// finds each one in a step or two; long gaps fall back to a binary
    /// search. One binary search per hit instead costs ~20 cache misses
    /// and dominated common-word queries ("data": 15 -> 4 ms on 1M names).
    fn entries_at<'s>(
        &'s self,
        offsets: impl Iterator<Item = usize> + 's,
    ) -> impl Iterator<Item = usize> + 's {
        /// Entries walked one by one before jumping with a binary search.
        const WALK: usize = 64;
        let mut cursor = 0usize;
        offsets.map(move |offset| {
            let len = self.entries.len();
            while cursor + 1 < len && self.entries[cursor + 1].lower_start as usize <= offset {
                cursor += 1;
                if cursor + WALK < len && self.entries[cursor + WALK].lower_start as usize <= offset
                {
                    cursor = self.entry_at(offset);
                    break;
                }
            }
            cursor
        })
    }

    fn entry_at(&self, offset: usize) -> usize {
        self.entries
            .partition_point(|e| e.lower_start as usize <= offset)
            .saturating_sub(1)
    }

    /// Where to look for candidates: every match contains every query word,
    /// so any word can drive the scan, and the rarest one means the fewest
    /// names to score ("document 0123" scores the names with "0123", not
    /// every "document"). Returns the arena offsets of the rarest word when
    /// it occurs fewer than [`RARE_TERM_LIMIT`] times; `None` means: scan
    /// for the longest word. Counting stops as soon as a word is known to
    /// be more common than the best so far, so common words cost little.
    fn needle_offsets(&self, query: &Query<'_>) -> Option<Vec<usize>> {
        if query.terms.len() < 2 {
            return None;
        }
        let haystack = self.lower.as_bytes();
        let mut best: Option<Vec<usize>> = None;
        for term in &query.terms {
            let limit = best.as_ref().map_or(RARE_TERM_LIMIT, Vec::len);
            let offsets: Vec<usize> = memmem::find_iter(haystack, term.as_bytes())
                .take(limit)
                .collect();
            if offsets.len() < limit {
                best = Some(offsets);
            }
        }
        best
    }

    /// Finds up to `limit` files whose name matches `query`, best first:
    /// name score adjusted by the location `Tier`, then by depth.
    pub fn search(&self, query: &Query<'_>, limit: usize) -> Vec<FileHit> {
        self.search_filtered(Some(query), &Filters::default(), limit)
    }

    /// The directory at `path` (any case) as (volume, id); a volume root
    /// gives the root's id. Only entries named like the last component
    /// have their path rebuilt.
    fn find_dir(&self, path: &std::path::Path) -> Option<(VolumeId, u64)> {
        let wanted = path.to_string_lossy().trim_end_matches('\\').to_lowercase();
        if let Some((&id, volume)) = self
            .volumes
            .iter()
            .find(|(_, v)| v.path.trim_end_matches('\\').to_lowercase() == wanted)
        {
            return Some((id, volume.root));
        }
        let name = wanted.rsplit('\\').next().filter(|n| !n.is_empty())?;
        let haystack = self.lower.as_bytes();
        let needle = format!("{name}\n");
        memmem::find_iter(haystack, needle.as_bytes())
            .filter_map(|offset| {
                let entry = &self.entries[self.entry_at(offset)];
                // The whole name, not the end of a longer one.
                (entry.lower_start as usize == offset).then_some(entry)
            })
            .filter(|e| e.flags & (DIR | DEAD) == DIR)
            .find(|e| self.path_of(e).is_some_and(|p| p.to_lowercase() == wanted))
            .map(|e| (e.volume, e.id()))
    }

    /// Whether `entry` lies below the directory `scope` (at any depth).
    /// `memo` holds, per entry index, whether the content of a directory
    /// already visited is in scope (1) or not (2), as in [`Self::tier_of`].
    fn in_scope(&self, entry: &Entry, scope: (VolumeId, u64), memo: &mut Vec<u8>) -> bool {
        if entry.volume != scope.0 {
            return false;
        }
        if memo.is_empty() {
            memo.resize(self.entries.len(), 0);
        }
        let mut chain: Vec<usize> = Vec::new();
        let mut parent = entry.parent();
        let inside = loop {
            if parent == scope.1 {
                break true;
            }
            let Some(index) = self.lookup(entry.volume, parent) else {
                break false; // reached the volume root (or an orphan)
            };
            match memo[index] {
                1 => break true,
                2 => break false,
                _ => {}
            }
            chain.push(index);
            if chain.len() > MAX_DEPTH {
                break false;
            }
            parent = self.entries[index].parent();
        };
        for index in chain {
            memo[index] = if inside { 1 } else { 2 };
        }
        inside
    }

    /// Like [`Self::search`], keeping only what passes `filters`. Without a
    /// query, lists everything that passes them (all PDFs, all folders,
    /// everything inside a folder), ranked by location, name length and
    /// depth.
    pub fn search_filtered(
        &self,
        query: Option<&Query<'_>>,
        filters: &Filters,
        limit: usize,
    ) -> Vec<FileHit> {
        if limit == 0 || (query.is_none() && filters.is_empty()) {
            return Vec::new();
        }
        let filter = filters.kind.as_ref();
        let (hidden_types, hidden_places) = (filters.hidden_types(), filters.hidden_places());
        let dated = filters.modified;
        // Folders change whenever their content does: by date, only files,
        // unless folders are asked for.
        let dated_dirs = matches!(filter, Some(FileFilter::Kind(FileKind::Folders)));
        let folder = match &filters.folder {
            Some(path) => match self.find_dir(path) {
                Some(found) => Some(found),
                None => return Vec::new(),
            },
            None => None,
        };
        let mut scope_memo: Vec<u8> = Vec::new();
        let keep = limit.saturating_mul(CANDIDATES_PER_RESULT);
        let mut best: BinaryHeap<Reverse<(u32, usize)>> = BinaryHeap::with_capacity(keep + 1);
        let mut last = usize::MAX;
        let mut tiers: Vec<u8> = Vec::new();
        let haystack = self.lower.as_bytes();
        // Candidate entries: those containing the rarest or longest query
        // word, or, without a query, those containing ".ext" (one
        // extension) or every entry (a kind).
        let candidates: Box<dyn Iterator<Item = usize> + '_> = match (query, filter) {
            (Some(query), _) => {
                let needle = query.longest_term();
                if needle.is_empty() {
                    return Vec::new();
                }
                let offsets: Box<dyn Iterator<Item = usize>> = match self.needle_offsets(query) {
                    Some(rare) => Box::new(rare.into_iter()),
                    None => Box::new(memmem::find_iter(haystack, needle.as_bytes())),
                };
                Box::new(self.entries_at(offsets))
            }
            (None, Some(FileFilter::Extension(ext))) => {
                let needle = format!(".{ext}");
                let offsets: Vec<usize> = memmem::find_iter(haystack, needle.as_bytes()).collect();
                Box::new(self.entries_at(offsets.into_iter()))
            }
            (None, _) => Box::new(0..self.entries.len()),
        };
        for index in candidates {
            if index == last {
                continue;
            }
            last = index;
            let entry = &self.entries[index];
            if entry.flags & DEAD != 0 {
                continue;
            }
            let is_dir = entry.flags & DIR != 0;
            if let Some(range) = dated
                && (!range.contains(self.modified[index]) || (is_dir && !dated_dirs))
            {
                continue;
            }
            let lower_name = self.lower_name(entry);
            if filter.is_some_and(|f| !f.matches(lower_name, is_dir))
                || (hidden_types && filters.hidden.hides_type(FileType::of(lower_name, is_dir)))
            {
                continue;
            }
            let score = match (query, dated) {
                (Some(query), _) => matcher::score_lower(query, lower_name),
                (None, Some(range)) => Some(recency_score(range, self.modified[index])),
                (None, None) => Some(unfiltered_score(lower_name)),
            };
            let Some(score) = score else {
                continue;
            };
            // Not even the best tier could lift it above the weakest result
            // kept: skip the ancestor walks of the folder scope and the tier.
            if best.len() >= keep
                && best
                    .peek()
                    .is_some_and(|Reverse((low, _))| score.saturating_add(USER_BONUS) <= *low)
            {
                continue;
            }
            if folder.is_some_and(|dir| !self.in_scope(entry, dir, &mut scope_memo)) {
                continue;
            }
            let tier = self.tier_of(entry, &mut tiers);
            if hidden_places && self.is_hidden(index, tier, filters.hidden) {
                continue;
            }
            let score = tier.apply(score);
            if best.len() < keep {
                best.push(Reverse((score, index)));
            } else if best.peek().is_some_and(|Reverse((low, _))| score > *low) {
                best.pop();
                best.push(Reverse((score, index)));
            }
        }
        self.collect_hits(best, limit)
    }

    /// The best candidates as hits, best first, without those under an
    /// excluded path.
    fn collect_hits(&self, best: BinaryHeap<Reverse<(u32, usize)>>, limit: usize) -> Vec<FileHit> {
        let mut hits: Vec<FileHit> = best
            .into_iter()
            .filter_map(|Reverse((score, index))| {
                let entry = &self.entries[index];
                let path = self.path_of(entry)?;
                let lower_path = path.to_lowercase();
                if self.exclude.iter().any(|e| lower_path.contains(e.as_str())) {
                    return None;
                }
                Some(FileHit {
                    score: adjust_for_path(score, &lower_path),
                    path: PathBuf::from(path),
                    is_dir: entry.flags & DIR != 0,
                    name: None,
                })
            })
            .collect();
        hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
        hits.truncate(limit);
        hits
    }
}

impl FileIndex {
    /// Whether the entry `index`, of location `tier`, is in a place
    /// `hidden` hides, or is such a place itself (the `Program Files`
    /// folder as well as its content).
    fn is_hidden(&self, index: usize, tier: Tier, hidden: Hidden) -> bool {
        let hides = |tier| matches!(tier, Some(Tier::Hideable(place)) if hidden.hides_place(place));
        hides(Some(tier)) || (self.entries[index].flags & DIR != 0 && hides(self.dir_tier(index)))
    }
}

/// Score of a name listed by a filter alone: shorter names first.
fn unfiltered_score(lower_name: &str) -> u32 {
    #[allow(clippy::cast_possible_truncation, reason = "clamped to 200")]
    let length = lower_name.chars().count().min(200) as u32;
    600 - length
}

/// Score of a file listed by date alone: the most recent first, from 600
/// (now or the end of the range) down to 200 (its start).
fn recency_score(range: DateRange, modified: u32) -> u32 {
    let span = u64::from(range.to.saturating_sub(range.from).max(1));
    let age = u64::from(range.to.saturating_sub(modified)).min(span);
    #[allow(clippy::cast_possible_truncation, reason = "at most 400")]
    let penalty = (age * 400 / span) as u32;
    600 - penalty
}

/// Deep paths are rarely what the user means.
fn adjust_for_path(score: u32, lower_path: &str) -> u32 {
    let mut score = i64::from(score);
    #[allow(clippy::cast_possible_wrap, reason = "bounded by the path length")]
    let depth = lower_path.matches('\\').count() as i64;
    score -= depth * 4;
    u32::try_from(score.max(1)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: u64 = 5;

    fn upsert(id: u64, parent: u64, name: &str, is_dir: bool) -> IndexEvent {
        upsert_on(2, id, parent, name, is_dir)
    }

    fn upsert_on(volume: VolumeId, id: u64, parent: u64, name: &str, is_dir: bool) -> IndexEvent {
        IndexEvent::Upsert {
            volume,
            id,
            parent,
            name: name.to_owned(),
            is_dir,
            modified: 0,
        }
    }

    #[test]
    fn times_fill_unknown_dates() {
        let mut index = sample();
        index.apply(IndexEvent::Touch {
            volume: 2,
            id: 15,
            modified: 900,
        });
        let mut times = vec![0u32; 24];
        times[13] = 1_200;
        times[15] = 1_200;
        index.apply(IndexEvent::Times { volume: 2, times });
        let range = |from, to| Filters {
            modified: Some(DateRange { from, to }),
            ..Filters::default()
        };
        let hits = scoped(&index, "", &range(1_100, 1_300));
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(hits[0].ends_with("2026.pdf"));
        // A time already known (from the journal) is kept.
        assert_eq!(scoped(&index, "", &range(800, 1_000)).len(), 1);
    }

    #[test]
    fn modification_dates() {
        let names = |index: &FileIndex, q: &str, f: &Filters| -> Vec<String> {
            scoped(index, q, f)
                .iter()
                .map(|p| p.rsplit('\\').next().unwrap_or_default().to_owned())
                .collect()
        };
        let mut index = sample();
        let touch = |id, modified| IndexEvent::Touch {
            volume: 2,
            id,
            modified,
        };
        index.apply(IndexEvent::Upsert {
            volume: 2,
            id: 30,
            parent: 12,
            name: "relazione.docx".into(),
            is_dir: false,
            modified: 1_000,
        });
        index.apply(touch(13, 2_000));
        // A rename keeps the time; a folder is not listed by date.
        index.apply(upsert(13, 12, "Data 2026.pdf", false));
        index.apply(touch(12, 1_500));
        let range = |from, to| Filters {
            modified: Some(DateRange { from, to }),
            ..Filters::default()
        };
        assert_eq!(
            names(&index, "", &range(500, 3_000)),
            ["Data 2026.pdf", "relazione.docx"]
        );
        assert_eq!(names(&index, "", &range(1_500, 3_000)), ["Data 2026.pdf"]);
        assert_eq!(
            names(&index, "relazione", &range(1_500, 3_000)),
            Vec::<String>::new()
        );
        assert_eq!(
            names(&index, "relazione", &range(0, 1_001)),
            ["relazione.docx"]
        );
        let folders = Filters {
            kind: Some(FileFilter::Kind(FileKind::Folders)),
            ..range(1_000, 2_000)
        };
        assert_eq!(names(&index, "", &folders), ["Downloads"]);
        index.compact();
        assert_eq!(names(&index, "", &range(1_500, 3_000)), ["Data 2026.pdf"]);
    }

    fn sample() -> FileIndex {
        let mut index = FileIndex::new(&[
            "\\$recycle.bin\\".to_owned(),
            "\\windows\\winsxs\\".to_owned(),
        ]);
        for event in [
            IndexEvent::Volume {
                volume: 2,
                root: ROOT,
                path: "C:\\".into(),
            },
            upsert(10, ROOT, "Users", true),
            upsert(11, 10, "mario", true),
            upsert(12, 11, "Downloads", true),
            upsert(
                13,
                12,
                "Mukherjee S. - Data Analytics with C# - 2026.pdf",
                false,
            ),
            upsert(14, 11, "AppData", true),
            upsert(15, 14, "data analysis cache.bin", false),
            upsert(16, ROOT, "$Recycle.Bin", true),
            upsert(17, 16, "Data Analytics old.pdf", false),
            upsert(20, ROOT, "Windows", true),
            upsert(21, 20, "WinSxS", true),
            upsert(22, 21, "amd64_data_analytics", true),
            upsert(23, 22, "data.dll", false),
            IndexEvent::Ready { volume: 2 },
        ] {
            index.apply(event);
        }
        index
    }

    fn search(index: &FileIndex, q: &str) -> Vec<String> {
        index
            .search(&Query::parse(q).unwrap(), 10)
            .into_iter()
            .map(|h| h.path.display().to_string())
            .collect()
    }

    #[test]
    fn finds_by_partial_words_with_full_path() {
        let index = sample();
        assert!(index.is_ready());
        let hits = search(&index, "Data Anal");
        assert_eq!(
            hits[0],
            r"C:\Users\mario\Downloads\Mukherjee S. - Data Analytics with C# - 2026.pdf"
        );
        // The AppData match is found but ranked lower; excluded folders are hidden.
        assert_eq!(hits.len(), 2);
        assert!(hits[1].contains("AppData"));
    }

    fn filtered(index: &FileIndex, q: &str, filter: &FileFilter) -> Vec<String> {
        let filters = Filters {
            kind: Some(filter.clone()),
            ..Filters::default()
        };
        scoped(index, q, &filters)
    }

    /// The settings' switches, as the launcher passes them.
    fn hiding(edit: impl FnOnce(&mut crate::Config)) -> Filters {
        let mut config = crate::Config::default();
        edit(&mut config);
        Filters {
            hidden: Hidden::from_config(&config),
            ..Filters::default()
        }
    }

    #[test]
    fn hidden_places_and_types() {
        let mut index = sample();
        for event in [
            upsert(30, ROOT, "Program Files", true),
            upsert(31, 30, "Data Studio", true),
            upsert(32, 31, "datastudio.exe", false),
            upsert(33, 12, "data notes.txt", false),
        ] {
            index.apply(event);
        }
        let all = scoped(&index, "data", &Filters::default());
        assert!(all.iter().any(|p| p.contains("Program Files")), "{all:?}");
        assert!(all.iter().any(|p| p.contains("AppData")), "{all:?}");

        let no_program_files = hiding(|c| c.file_search.exclude_program_files = true);
        let hits = scoped(&index, "data", &no_program_files);
        assert!(
            !hits.iter().any(|p| p.contains("Program Files")),
            "{hits:?}"
        );
        assert!(hits.iter().any(|p| p.contains("AppData")), "{hits:?}");
        // The folder itself is hidden too.
        assert!(scoped(&index, "program", &no_program_files).is_empty());

        let no_system = hiding(|c| c.file_search.exclude_system_folders = true);
        let hits = scoped(&index, "data", &no_system);
        assert!(!hits.iter().any(|p| p.contains("AppData")), "{hits:?}");
        assert!(hits.iter().any(|p| p.contains("Program Files")), "{hits:?}");

        let no_pdf = hiding(|c| c.results.pdf = false);
        let hits = scoped(&index, "data", &no_pdf);
        let pdf = |p: &String| {
            std::path::Path::new(p)
                .extension()
                .is_some_and(|e| e == "pdf")
        };
        assert!(!hits.iter().any(pdf), "{hits:?}");
        assert!(hits.iter().any(|p| p.ends_with("notes.txt")), "{hits:?}");
        // A pdf tag still lists them.
        let tagged = Filters {
            kind: Some(FileFilter::Extension("pdf".into())),
            ..no_pdf
        };
        assert_eq!(scoped(&index, "data", &tagged).len(), 1);
    }

    fn scoped(index: &FileIndex, q: &str, filters: &Filters) -> Vec<String> {
        let query = Query::parse(q);
        index
            .search_filtered(query.as_ref(), filters, 10)
            .into_iter()
            .map(|h| h.path.display().to_string())
            .collect()
    }

    #[test]
    fn filters_by_extension_and_kind() {
        let index = sample();
        let pdf = FileFilter::Extension("pdf".into());
        let only_pdf = filtered(&index, "", &pdf);
        assert_eq!(only_pdf.len(), 1);
        assert!(only_pdf[0].ends_with("2026.pdf"));
        assert_eq!(filtered(&index, "data", &pdf), only_pdf);
        assert!(filtered(&index, "cache", &pdf).is_empty());
        let folders = filtered(&index, "", &FileFilter::Kind(FileKind::Folders));
        assert!(folders.iter().any(|p| p == r"C:\Users\mario\Downloads"));
        assert!(
            !folders
                .iter()
                .any(|p| PathBuf::from(p).extension().is_some_and(|e| e == "pdf"))
        );
        let docs = FileFilter::Kind(FileKind::Documents);
        assert_eq!(filtered(&index, "anal", &docs), only_pdf);
    }

    #[test]
    fn folder_scope() {
        let index = sample();
        let inside = |q: &str, folder: &str| {
            let filters = Filters {
                kind: None,
                folder: Some(PathBuf::from(folder)),
                ..Filters::default()
            };
            scoped(&index, q, &filters)
        };
        // Everything below the folder, at any depth, but not the folder.
        let all = inside("", r"c:\users\MARIO\");
        assert_eq!(all.len(), 4, "{all:?}");
        assert!(!all.iter().any(|p| p == r"C:\Users\mario"));
        assert_eq!(
            inside("data", r"C:\Users\mario\Downloads"),
            [r"C:\Users\mario\Downloads\Mukherjee S. - Data Analytics with C# - 2026.pdf"]
        );
        assert!(inside("cache", r"C:\Users\mario\Downloads").is_empty());
        assert_eq!(inside("cache", r"C:\Users").len(), 1);
        // A volume root covers the volume; an unknown folder finds nothing.
        assert_eq!(inside("cache", r"C:\").len(), 1);
        assert!(inside("data", r"C:\Nowhere").is_empty());
        // Folders only, inside a folder: the `/` search after a Tab.
        let folders = scoped(
            &index,
            "",
            &Filters::folders_in(Some(PathBuf::from(r"C:\Users"))),
        );
        assert_eq!(
            folders,
            [
                r"C:\Users\mario",
                r"C:\Users\mario\AppData",
                r"C:\Users\mario\Downloads"
            ]
        );
    }

    #[test]
    fn excluded_folders_are_pruned_after_the_scan() {
        let index = sample();
        // Users, mario, Downloads, pdf, AppData, cache, Windows remain.
        assert_eq!(index.len(), 7);
        assert!(search(&index, "data.dll").is_empty());
    }

    #[test]
    fn original_case_is_kept() {
        let index = sample();
        let hit = &index.search(&Query::parse("mukherjee").unwrap(), 1)[0];
        assert!(
            hit.path
                .display()
                .to_string()
                .ends_with("Mukherjee S. - Data Analytics with C# - 2026.pdf")
        );
        assert_eq!(search(&index, "users")[0], r"C:\Users");
    }

    #[test]
    fn case_masks_and_utf8_names_survive_compaction() {
        let mut index = sample();
        for event in [
            upsert(30, 12, "ReadMe FIRST of All 2026.TXT", false),
            upsert(31, 12, "Città di Ùdine.PDF", false),
            upsert(32, 12, "Old Draft.DOCX", false),
            upsert(33, 12, "x", false),
            IndexEvent::Remove { volume: 2, id: 32 },
            IndexEvent::Ready { volume: 2 },
        ] {
            index.apply(event);
        }
        let downloads = r"C:\Users\mario\Downloads\";
        assert_eq!(
            search(&index, "readme"),
            [format!("{downloads}ReadMe FIRST of All 2026.TXT")]
        );
        assert_eq!(
            search(&index, "udine"),
            Vec::<String>::new(),
            "accents are not folded"
        );
        assert_eq!(
            search(&index, "ùdine"),
            [format!("{downloads}Città di Ùdine.PDF")]
        );
        assert!(search(&index, "draft").is_empty());
        // An unchanged rename keeps the entry (same original spelling).
        index.apply(upsert(30, 12, "ReadMe FIRST of All 2026.TXT", false));
        index.apply(upsert(30, 12, "README first of all 2026.txt", false));
        assert_eq!(
            search(&index, "readme"),
            [format!("{downloads}README first of all 2026.txt")]
        );
    }

    #[test]
    fn rename_move_and_delete() {
        let mut index = sample();
        index.apply(upsert(13, 11, "report.pdf", false));
        assert!(search(&index, "analytics with").is_empty());
        assert_eq!(search(&index, "report"), [r"C:\Users\mario\report.pdf"]);
        index.apply(IndexEvent::Remove { volume: 2, id: 13 });
        assert!(search(&index, "report").is_empty());
    }

    #[test]
    fn reused_record_with_new_sequence_is_a_new_file() {
        let mut index = sample();
        let reused = (2u64 << 48) | 0xD;
        index.apply(IndexEvent::Remove {
            volume: 2,
            id: reused,
        });
        // Old file (sequence 0) is untouched by a removal of sequence 2.
        assert_eq!(search(&index, "mukherjee").len(), 1);
    }

    #[test]
    fn renaming_a_folder_updates_children_paths() {
        let mut index = sample();
        index.apply(upsert(12, 11, "Scaricati", true));
        assert_eq!(
            search(&index, "mukherjee")[0],
            r"C:\Users\mario\Scaricati\Mukherjee S. - Data Analytics with C# - 2026.pdf"
        );
    }

    #[test]
    fn orphans_are_skipped() {
        let mut index = sample();
        index.apply(upsert(99, 98, "orphan.txt", false));
        assert!(search(&index, "orphan").is_empty());
    }

    #[test]
    fn new_files_after_the_scan_do_not_double_the_buffers() {
        let mut index = FileIndex::new(&[]);
        index.apply(IndexEvent::Volume {
            volume: 1,
            root: 5,
            path: r"C:\".into(),
        });
        for i in 0..100_000u64 {
            index.apply(upsert_on(1, 100 + i, 5, &format!("file {i}.txt"), false));
        }
        index.apply(IndexEvent::Ready { volume: 1 });
        let before = index.memory_stats().total();
        index.apply(upsert_on(1, 100_100, 5, "new file.txt", false));
        let after = index.memory_stats().total();
        assert!(after < before + before / 16, "{before} -> {after}");
    }

    #[test]
    fn compaction_keeps_live_entries() {
        let mut index = sample();
        for i in 0..200_001u64 {
            index.apply(upsert(1_000, 12, &format!("tmp{}", i % 7), false));
        }
        assert!(index.dead < 200_000);
        assert_eq!(search(&index, "Data Anal").len(), 2);
        assert_eq!(search(&index, "tmp").len(), 1);
    }

    #[test]
    fn volume_restart_drops_old_entries() {
        let mut index = sample();
        index.apply(IndexEvent::Volume {
            volume: 2,
            root: ROOT,
            path: "C:\\".into(),
        });
        assert!(index.is_empty());
        assert!(!index.is_ready());
    }

    #[test]
    fn user_folders_beat_thousands_of_system_matches() {
        let mut index = sample();
        // More AppData matches than the candidate heap holds: before
        // location tiers, the Downloads PDF never made it into the results.
        for i in 0..5_000u64 {
            index.apply(upsert(1_000 + i, 14, &format!("data {i}"), false));
        }
        for query in ["data", "analy", "Data Anal"] {
            let hits = search(&index, query);
            assert!(
                hits[0].ends_with(r"Downloads\Mukherjee S. - Data Analytics with C# - 2026.pdf"),
                "{query}: {hits:?}"
            );
        }
    }

    #[test]
    fn system_folders_rank_below_ordinary_ones() {
        let mut index = sample();
        index.apply(upsert(30, ROOT, "Projects", true));
        index.apply(upsert(31, 30, "notes.txt", false));
        index.apply(upsert(32, 20, "notes.txt", false));
        let hits = search(&index, "notes");
        assert_eq!(hits, [r"C:\Projects\notes.txt", r"C:\Windows\notes.txt"]);
    }

    #[test]
    fn redirected_user_folders_are_resolved_by_path() {
        let mut index = sample();
        index.apply(upsert(40, 11, "OneDrive", true));
        index.apply(upsert(41, 40, "Desktop", true));
        index.apply(upsert(42, 41, "budget.xlsx", false));
        index.apply(upsert(43, ROOT, "budget.xlsx", false));
        // Not under `Users\<name>\Desktop`: only the configured path makes it a user folder.
        assert_eq!(search(&index, "budget")[0], r"C:\budget.xlsx");
        index.set_user_roots(&[r"C:\Users\mario\OneDrive\Desktop\".to_owned()]);
        assert_eq!(
            search(&index, "budget")[0],
            r"C:\Users\mario\OneDrive\Desktop\budget.xlsx"
        );
        // Renaming the folder keeps its rank: it is tracked by id.
        index.apply(upsert(41, 40, "Scrivania", true));
        assert_eq!(
            search(&index, "budget")[0],
            r"C:\Users\mario\OneDrive\Scrivania\budget.xlsx"
        );
    }
    #[test]
    fn multi_word_queries_scan_for_the_rarest_word() {
        let mut index = sample();
        for i in 0..2_000u64 {
            index.apply(upsert(
                1_000 + i,
                12,
                &format!("document {i:04}.pdf"),
                false,
            ));
        }
        let query = Query::parse("document 0123").unwrap();
        // "0123" occurs once, "document" 2 000 times.
        assert_eq!(index.needle_offsets(&query).map(|o| o.len()), Some(1));
        assert_eq!(
            search(&index, "document 0123"),
            [r"C:\Users\mario\Downloads\document 0123.pdf"]
        );
        // Words in any order, single words and phrases still match.
        assert_eq!(search(&index, "0123 doc").len(), 1);
        assert_eq!(search(&index, "analytics with").len(), 1);
        assert!(
            index
                .needle_offsets(&Query::parse("data").unwrap())
                .is_none()
        );
    }
    /// Prints memory per file and search times for a synthetic index of a
    /// million files in 50 000 folders spread over user, ordinary and
    /// system locations:
    /// `cargo test -p lumen-core --release memory_per_file -- --ignored --nocapture`
    #[test]
    #[ignore = "benchmark"]
    fn memory_per_file() {
        let mut index = FileIndex::new(&[]);
        index.apply(IndexEvent::Volume {
            volume: 2,
            root: ROOT,
            path: "C:\\".into(),
        });
        index.apply(upsert(10, ROOT, "Users", true));
        index.apply(upsert(11, 10, "mario", true));
        index.apply(upsert(12, 11, "Downloads", true));
        index.apply(upsert(13, 11, "AppData", true));
        index.apply(upsert(14, 13, "Local", true));
        index.apply(upsert(15, ROOT, "Projects", true));
        let parents = [12, 14, 15];
        for d in 0..50_000u64 {
            let parent = parents[(d % 3) as usize];
            index.apply(upsert(100 + d, parent, &format!("folder{d}"), true));
        }
        for i in 0..1_000_000u64 {
            let parent = 100 + i % 50_000;
            let name = if i % 10 == 0 {
                format!("data cache {i:07}.bin")
            } else {
                format!("Document_{i:07}.pdf")
            };
            index.apply(upsert(100_000 + i, parent, &name, false));
        }
        index.apply(IndexEvent::Ready { volume: 2 });
        println!("{}", index.memory_stats());
        for q in ["data", "document 0123", "analy", "data analy"] {
            let query = Query::parse(q).unwrap();
            let runs = 20u32;
            let start = std::time::Instant::now();
            let mut hits = 0;
            for _ in 0..runs {
                hits = index.search(&query, 12).len();
            }
            println!(
                "search {q:?}: {:?} per query, {hits} hits",
                start.elapsed() / runs
            );
        }
    }
}
