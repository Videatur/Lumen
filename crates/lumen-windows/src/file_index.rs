//! The live file index: NTFS MFT + USN journal (elevated), or a periodic
//! directory walk as fallback. Implements [`FileSearcher`].
//!
//! The launcher itself runs *without* administrator rights, so the apps
//! it starts are not elevated. Reading the MFT needs them: like
//! Everything, a Windows service (`Lumen Index`, see [`crate::service`],
//! installed with Lumen, see [`crate::install`]) reads it and streams
//! [`IndexEvent`]s through a named pipe; the index itself lives in the
//! launcher's memory. If the service cannot be used, a copy of the
//! executable is started elevated (`--index-helper`, one UAC prompt per
//! start) and streams the same events.

use std::fs::{File, OpenOptions};
use std::io::BufReader;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lumen_core::config::{FileSearchConfig, IndexMode};
use lumen_core::file_filter::{FileFilter, FileKind, Filters};
use lumen_core::file_index::{FileIndex, IndexEvent, protocol};
use lumen_core::matcher::{self, Query};
use lumen_core::platform::{FileHit, FileSearcher};
use lumen_core::{Error, Result, i18n};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{
    INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Videos, IShellItem, KF_FLAG_DEFAULT, SHCreateItemFromParsingName,
    SHGetKnownFolderPath, SIGDN_NORMALDISPLAY,
};
use windows::core::{GUID, HSTRING};

use crate::ProcessMemory;
use crate::com::{ComGuard, display_name, take_co_string};
use crate::elevation::{is_elevated, spawn_self_elevated};
use crate::install;
use crate::ntfs::NtfsVolume;
use crate::secure::PIPE_CLIENT_QOS;
use crate::service::{self, Connect};
use crate::volumes::fixed_drives;
use crate::{pipe, walk};

/// Command-line switch of the elevated helper.
pub const HELPER_ARG: &str = "--index-helper";
/// Events applied per write-lock acquisition at most.
const MAX_BATCH: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Mft,
    Walk,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    Starting,
    Scanning(Source),
    Live(Source),
    Failed,
}

#[derive(Debug)]
struct Shared {
    index: RwLock<FileIndex>,
    status: Mutex<Status>,
    /// The elevated helper was started and its UAC prompt is not answered
    /// yet: the launcher waits before showing its first window, which the
    /// prompt would otherwise hide at once.
    elevating: AtomicBool,
    /// Live entries, refreshed after every write: the footer reads it on
    /// each frame without waiting for the index lock.
    files: AtomicUsize,
    started: Instant,
    /// The user's folders with the names Explorer shows for them, read
    /// once by the indexer thread.
    known: OnceLock<Vec<KnownFolder>>,
}

impl Shared {
    fn set_status(&self, status: Status) {
        *self.status.lock().unwrap_or_else(PoisonError::into_inner) = status;
    }

    fn apply(&self, batch: Vec<IndexEvent>) {
        let mut index = self.index.write().unwrap_or_else(PoisonError::into_inner);
        for event in batch {
            index.apply(event);
        }
        let ready = index.is_ready();
        self.files.store(index.len(), Ordering::Relaxed);
        drop(index);
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        if let (true, Status::Scanning(source)) = (ready, &*status) {
            *status = Status::Live(*source);
            drop(status);
            self.log_ready();
        }
    }

    /// Logs how long the scan took and what the index costs in memory.
    fn log_ready(&self) {
        let stats = self
            .index
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .memory_stats();
        log::info!(
            "file index ready after {:.1?}: {stats}",
            self.started.elapsed()
        );
        if let Some(memory) = ProcessMemory::current() {
            log::info!("process memory with the index loaded: {memory}");
        }
    }
}

/// The live file index, shared between the indexer thread and searches.
#[derive(Debug, Clone)]
pub struct WindowsFileIndex {
    shared: Arc<Shared>,
}

impl WindowsFileIndex {
    /// Starts indexing on a background thread and returns immediately.
    pub fn start(config: FileSearchConfig) -> Self {
        let mut index = FileIndex::new(&config.exclude);
        index.set_user_roots(&user_folders());
        let shared = Arc::new(Shared {
            index: RwLock::new(index),
            status: Mutex::new(Status::Starting),
            elevating: AtomicBool::new(
                config.enabled && config.mode == IndexMode::Auto && !is_elevated(),
            ),
            files: AtomicUsize::new(0),
            started: Instant::now(),
            known: OnceLock::new(),
        });
        if config.enabled {
            let worker = shared.clone();
            let spawned = std::thread::Builder::new()
                .name("lumen-file-index".into())
                .spawn(move || {
                    let _ = worker.known.set(known_folders());
                    run(&worker, &config);
                });
            if let Err(err) = spawned {
                log::error!("cannot start the file indexer: {err}");
                shared.set_status(Status::Failed);
            }
        }
        Self { shared }
    }

    /// True while the UAC prompt of the index helper may be on screen.
    pub fn awaiting_elevation(&self) -> bool {
        self.shared.elevating.load(Ordering::Acquire)
    }
}

/// The current user's Desktop, Downloads, Documents, Pictures, Music and
/// Videos, wherever they really are (`OneDrive`, another drive, ...).
fn user_folders() -> Vec<String> {
    let ids: [&GUID; 6] = [
        &FOLDERID_Desktop,
        &FOLDERID_Downloads,
        &FOLDERID_Documents,
        &FOLDERID_Pictures,
        &FOLDERID_Music,
        &FOLDERID_Videos,
    ];
    let folders: Vec<String> = ids
        .into_iter()
        .filter_map(|id| {
            // SAFETY: `id` is a valid known-folder id; the returned string is ours.
            let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
            // SAFETY: SHGetKnownFolderPath allocates with CoTaskMemAlloc.
            unsafe { take_co_string(path) }
        })
        .collect();
    log::info!("user folders ranked first: {}", folders.join(", "));
    folders
}

/// A user folder and the name Explorer shows for it: on an Italian
/// Windows `C:\Users\x\Documents` is shown as "Documenti".
#[derive(Debug, Clone)]
struct KnownFolder {
    path: PathBuf,
    lower_path: String,
    name: String,
    lower_name: String,
}

/// [`user_folders`] with their localized names. Needs COM (shell items).
fn known_folders() -> Vec<KnownFolder> {
    let Ok(_com) = ComGuard::apartment() else {
        return Vec::new();
    };
    user_folders()
        .into_iter()
        .filter_map(|path| {
            // SAFETY: `path` is a NUL-terminated wide string for the call.
            let item: IShellItem =
                unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_str()), None) }.ok()?;
            let name = display_name(&item, SIGDN_NORMALDISPLAY)?;
            Some(KnownFolder {
                lower_path: path.to_lowercase(),
                lower_name: name.to_lowercase(),
                path: PathBuf::from(path),
                name,
            })
        })
        .inspect(|k| log::debug!("known folder {} shown as {}", k.path.display(), k.name))
        .collect()
}

/// `FILE_ATTRIBUTE_REPARSE_POINT`.
const REPARSE_POINT: u32 = 0x400;

/// Where a junction leads (`C:\Users\x\Documenti` → `...\Documents`):
/// the index lists junctions as empty folders, as their content is
/// indexed under the target. `None` for an ordinary folder.
fn junction_target(path: &Path) -> Option<PathBuf> {
    use std::os::windows::fs::MetadataExt as _;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if meta.file_attributes() & REPARSE_POINT == 0 {
        return None;
    }
    let target = std::fs::canonicalize(path).ok()?;
    let target = strip_verbatim(&target);
    (!same_path(&target, path)).then_some(target)
}

/// `\\?\C:\x` → `C:\x` (what `canonicalize` returns on Windows).
fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

fn same_path(a: &Path, b: &Path) -> bool {
    let a = a.to_string_lossy();
    let b = b.to_string_lossy();
    a.trim_end_matches('\\').to_lowercase() == b.trim_end_matches('\\').to_lowercase()
}

/// Makes folder hits point where Windows means: junctions are replaced by
/// their target, keeping the name searched for; the user's folders get
/// the name Explorer shows ("Documenti"), which is also searchable even
/// where no junction has that name. Duplicates keep their best score.
fn localize(
    hits: Vec<FileHit>,
    known: &[KnownFolder],
    query: Option<&Query<'_>>,
    filters: &Filters,
    limit: usize,
) -> Vec<FileHit> {
    let folders_allowed = matches!(
        filters.kind,
        None | Some(FileFilter::Kind(FileKind::Folders))
    );
    let scope_prefix = filters.folder.as_deref().map(|f| {
        format!(
            "{}\\",
            f.to_string_lossy().trim_end_matches('\\').to_lowercase()
        )
    });
    let mut out: Vec<FileHit> = hits
        .into_iter()
        .filter_map(|mut hit| {
            if hit.is_dir
                && let Some(target) = junction_target(&hit.path)
            {
                // A junction inside the tagged folder that leads out of it
                // (`Documents\Video` → `Videos`) is not its content.
                if scope_prefix.as_ref().is_some_and(|s| {
                    !format!("{}\\", target.to_string_lossy().to_lowercase())
                        .starts_with(s.as_str())
                }) {
                    return None;
                }
                hit.name = hit
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned());
                hit.path = target;
            }
            if let Some(k) = known
                .iter()
                .find(|k| hit.is_dir && same_path(&hit.path, &k.path))
            {
                hit.name = Some(k.name.clone());
            }
            Some(hit)
        })
        .collect();
    if let Some(query) = query
        && folders_allowed
    {
        for k in known {
            let inside = scope_prefix
                .as_ref()
                .is_none_or(|s| k.lower_path.starts_with(s.as_str()));
            let Some(score) = matcher::score_lower(query, &k.lower_name) else {
                continue;
            };
            if inside {
                #[allow(clippy::cast_possible_truncation, reason = "a path depth")]
                let depth = k.lower_path.matches('\\').count() as u32;
                out.push(FileHit {
                    path: k.path.clone(),
                    is_dir: true,
                    score: score.saturating_sub(depth * 4).max(1),
                    name: Some(k.name.clone()),
                });
            }
        }
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    let mut seen = std::collections::HashSet::new();
    out.retain(|h| {
        filters.keeps(&h.path, h.is_dir) && seen.insert(h.path.to_string_lossy().to_lowercase())
    });
    out.truncate(limit);
    out
}

impl FileSearcher for WindowsFileIndex {
    fn search(&self, query: &str, filters: &Filters, limit: usize) -> Result<Vec<FileHit>> {
        let query = Query::parse(query);
        if query.is_none() && filters.is_empty() {
            return Ok(Vec::new());
        }
        let index = self
            .shared
            .index
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let hits = index.search_filtered(query.as_ref(), filters, limit);
        drop(index);
        let known = self.shared.known.get().map_or(&[][..], Vec::as_slice);
        Ok(localize(hits, known, query.as_ref(), filters, limit))
    }

    fn status(&self) -> Option<String> {
        let count = i18n::format_integer(
            u64::try_from(self.shared.files.load(Ordering::Relaxed)).unwrap_or(u64::MAX),
        );
        let status = self
            .shared
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let m = i18n::t();
        match status {
            Status::Starting => Some(m.files_starting.to_owned()),
            Status::Scanning(_) => Some(i18n::fill(m.files_scanning, count)),
            // Ready: nothing to say (the footer only reports progress and
            // failures).
            Status::Live(_) => None,
            Status::Failed => Some(m.files_failed.to_owned()),
        }
    }
}

fn run(shared: &Arc<Shared>, config: &FileSearchConfig) {
    if config.mode == IndexMode::Auto {
        let result = if is_elevated() {
            run_mft_in_process(shared)
        } else {
            run_via_service(shared)
        };
        shared.elevating.store(false, Ordering::Release);
        match result {
            Ok(()) => return,
            Err(err) => {
                log::warn!("NTFS index unavailable ({err}); falling back to a directory walk");
            }
        }
    }
    run_walk(shared, config);
}

fn open_ntfs_volumes() -> Vec<NtfsVolume> {
    fixed_drives()
        .into_iter()
        .filter(|d| d.is_ntfs)
        .filter_map(|drive| {
            NtfsVolume::open(drive)
                .inspect_err(|err| log::warn!("{err}"))
                .ok()
        })
        .collect()
}

/// Already elevated (e.g. started "as administrator"): read the MFT here.
fn run_mft_in_process(shared: &Arc<Shared>) -> Result<()> {
    let volumes = open_ntfs_volumes();
    if volumes.is_empty() {
        return Err(Error::Platform("no NTFS volume could be opened".into()));
    }
    shared.set_status(Status::Scanning(Source::Mft));
    std::thread::scope(|scope| {
        for volume in &volumes {
            scope.spawn(move || {
                let result = volume.run(&mut |batch| {
                    shared.apply(batch);
                    true
                });
                if let Err(err) = result {
                    log::error!("volume {}: {err}", volume.volume());
                }
            });
        }
    });
    Ok(())
}

/// Not elevated: start the elevated helper and consume its event stream.
fn run_via_helper(shared: &Arc<Shared>) -> Result<()> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = format!("{}{}-{nanos}", pipe::PREFIX, std::process::id());
    let server = pipe::create_server(&name)?;
    let Some(process) =
        spawn_self_elevated(&format!("{HELPER_ARG} {name} {}", std::process::id()))?
    else {
        return Err(Error::Platform("administrator rights refused".into()));
    };

    // If the helper dies before connecting, ConnectNamedPipe would block
    // forever: connect to ourselves to release it (the stream is then empty).
    let connected = Arc::new(AtomicBool::new(false));
    let watchdog_connected = connected.clone();
    let watchdog_name = name.clone();
    std::thread::spawn(move || {
        // SAFETY: `process` is a live process handle owned by this closure.
        unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), INFINITE) };
        if !watchdog_connected.load(Ordering::Acquire) {
            let _ = OpenOptions::new()
                .write(true)
                .security_qos_flags(PIPE_CLIENT_QOS)
                .open(&watchdog_name);
        }
    });

    log::info!("elevated index helper started, waiting on {name}");
    let accepted = pipe::accept(&server);
    shared.elevating.store(false, Ordering::Release);
    accepted?;
    connected.store(true, Ordering::Release);
    shared.set_status(Status::Scanning(Source::Mft));

    let received = consume(shared, File::from(server));
    if received == 0 {
        Err(Error::Platform(
            "the index helper exited without data".into(),
        ))
    } else {
        Err(Error::Platform("the index helper stopped".into()))
    }
}

/// Applies the events read from `stream` until it ends; returns how many.
fn consume(shared: &Shared, stream: File) -> usize {
    let mut reader = BufReader::with_capacity(1 << 20, stream);
    let mut batch = Vec::new();
    let mut received = 0usize;
    loop {
        match protocol::decode(&mut reader) {
            Ok(Some(event)) => {
                batch.push(event);
                received += 1;
                // Apply when the pipe has nothing more buffered, so changes
                // are visible at once but bulk scans take few locks.
                if batch.len() >= MAX_BATCH || reader.buffer().is_empty() {
                    shared.apply(std::mem::take(&mut batch));
                }
            }
            Ok(None) => break,
            Err(err) => {
                log::error!("index stream: {err}");
                break;
            }
        }
    }
    shared.apply(batch);
    received
}

/// Not elevated: read the index from the `Lumen Index` service. The
/// installed Lumen repairs a missing or outdated service (one UAC prompt);
/// another copy (a development build) uses the service if it matches, else
/// the elevated helper.
fn run_via_service(shared: &Arc<Shared>) -> Result<()> {
    let mut repaired = !install::is_installed_copy();
    loop {
        match service::connect() {
            Connect::Stream(stream) => {
                shared.elevating.store(false, Ordering::Release);
                shared.set_status(Status::Scanning(Source::Mft));
                log::info!("reading the file index from the Lumen Index service");
                let received = consume(shared, stream);
                log::warn!("the index service closed the stream after {received} event(s)");
                // Stopped or being updated: it usually comes back shortly.
                if !service::wait_until_running(Duration::from_secs(30)) {
                    return Err(Error::Platform("the index service stopped".into()));
                }
            }
            reason if !repaired => {
                log::info!("index service: {reason}; repairing the installation (UAC prompt)");
                repaired = true;
                match install::install_elevated() {
                    Ok(true) => {}
                    Ok(false) => {
                        return Err(Error::Platform("administrator rights refused".into()));
                    }
                    Err(err) => {
                        log::error!("cannot repair the index service: {err}");
                        return run_via_helper(shared);
                    }
                }
            }
            reason => {
                log::warn!("index service {reason}; using the elevated helper");
                return run_via_helper(shared);
            }
        }
    }
}

/// Fallback: walk the configured folders, then rescan periodically.
fn run_walk(shared: &Arc<Shared>, config: &FileSearchConfig) {
    let roots: Vec<PathBuf> = if config.scopes.is_empty() {
        fixed_drives()
            .iter()
            .map(|d| PathBuf::from(d.root()))
            .collect()
    } else {
        config.scopes.clone()
    };
    let exclude: Vec<String> = config.exclude.iter().map(|e| e.to_lowercase()).collect();
    let mut first = true;
    loop {
        shared.set_status(Status::Scanning(Source::Walk));
        let (tx, rx) = std::sync::mpsc::channel::<Vec<IndexEvent>>();
        // The first scan fills the live index progressively; later scans
        // build a fresh one and swap it in, so results never disappear.
        let mut fresh = (!first).then(|| FileIndex::new(&config.exclude));
        std::thread::scope(|scope| {
            for (i, root) in roots.iter().enumerate() {
                let Ok(volume) = u8::try_from(i) else { break };
                let tx = tx.clone();
                let exclude = &exclude;
                scope.spawn(move || walk::walk(volume, root, exclude, tx));
            }
            drop(tx);
            for batch in rx {
                match fresh.as_mut() {
                    Some(index) => batch.into_iter().for_each(|e| index.apply(e)),
                    None => shared.apply(batch),
                }
            }
        });
        if let Some(index) = fresh {
            shared.files.store(index.len(), Ordering::Relaxed);
            *shared.index.write().unwrap_or_else(PoisonError::into_inner) = index;
        }
        shared.set_status(Status::Live(Source::Walk));
        shared.log_ready();
        first = false;
        std::thread::sleep(Duration::from_secs(config.rescan_minutes.max(1) * 60));
    }
}

/// Entry point of the elevated helper process (`--index-helper <pipe> <pid>`):
/// reads every NTFS volume and streams events until the launcher exits.
pub fn run_index_helper(pipe_name: &str, parent_pid: u32) -> Result<()> {
    if !pipe_name.starts_with(pipe::PREFIX) {
        return Err(Error::Platform(format!("unexpected pipe name {pipe_name}")));
    }
    // Exit with the launcher, even while blocked reading a journal.
    // SAFETY: plain FFI call; the handle is owned below.
    let parent = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, parent_pid) }
        .map_err(|e| Error::Platform(format!("OpenProcess({parent_pid}): {e}")))?;
    // SAFETY: OpenProcess succeeded; we own the handle.
    let parent = unsafe { OwnedHandle::from_raw_handle(parent.0) };
    std::thread::spawn(move || {
        // SAFETY: `parent` is a live process handle.
        unsafe { WaitForSingleObject(HANDLE(parent.as_raw_handle()), INFINITE) };
        log::info!("launcher {parent_pid} exited; index helper stopping");
        std::process::exit(0);
    });
    log::info!(
        "index helper started for launcher {parent_pid} (elevated: {})",
        is_elevated()
    );

    // The launcher (not elevated) serves this pipe: it must not be able to
    // act with this process's administrator rights.
    let out = OpenOptions::new()
        .security_qos_flags(PIPE_CLIENT_QOS)
        .write(true)
        .open(pipe_name)
        .map_err(|e| Error::Platform(format!("cannot open {pipe_name}: {e}")))?;
    stream_index(out)?;
    if let Some(memory) = ProcessMemory::current() {
        log::info!("index helper memory: {memory}");
    }
    Ok(())
}

/// Reads every NTFS volume and writes its events to `out` (see
/// [`protocol`]), then follows the change journals. Returns when `out`
/// is closed by the reader or no volume can be read any more.
///
/// The first volume that finds `out` closed wakes the others: each waits
/// for a change on its own drive, and a quiet one would keep its thread,
/// and the client's slot in the service, for hours.
pub(crate) fn stream_index(out: impl std::io::Write + Send) -> Result<()> {
    let out = Mutex::new(out);
    let closed = AtomicBool::new(false);
    let volumes = open_ntfs_volumes();
    if volumes.is_empty() {
        return Err(Error::Platform("no NTFS volume could be opened".into()));
    }
    log::info!(
        "reading {} NTFS volume(s): {}",
        volumes.len(),
        volumes
            .iter()
            .map(NtfsVolume::root)
            .collect::<Vec<_>>()
            .join(", ")
    );
    // Held by each running volume, so that it is released even on a panic.
    let running = Arc::new(());
    std::thread::scope(|scope| {
        for volume in &volumes {
            let (out, closed, volumes) = (&out, &closed, &volumes);
            let running = running.clone();
            scope.spawn(move || {
                let result = volume.run(&mut |batch| {
                    let mut bytes = Vec::with_capacity(batch.len() * 48);
                    for event in &batch {
                        protocol::encode(event, &mut bytes);
                    }
                    let mut out = out.lock().unwrap_or_else(PoisonError::into_inner);
                    match out.write_all(&bytes).and_then(|()| out.flush()) {
                        Ok(()) => true,
                        Err(err) => {
                            log::info!("pipe closed ({err}); stopping {}", volume.root());
                            closed.store(true, Ordering::Release);
                            false
                        }
                    }
                });
                if let Err(err) = result {
                    log::error!("volume {}: {err}", volume.volume());
                }
                let others = Arc::downgrade(&running);
                drop(running);
                while closed.load(Ordering::Acquire) && others.strong_count() > 0 {
                    volumes.iter().for_each(NtfsVolume::cancel);
                    std::thread::sleep(Duration::from_millis(20));
                }
            });
        }
        drop(running);
    });
    Ok(())
}

#[cfg(test)]
mod localize_tests {
    use super::*;

    fn known() -> Vec<KnownFolder> {
        vec![KnownFolder {
            path: PathBuf::from(r"Z:\Users\x\Pictures"),
            lower_path: r"z:\users\x\pictures".into(),
            name: "Immagini".into(),
            lower_name: "immagini".into(),
        }]
    }

    #[test]
    fn paths() {
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\C:\Users")),
            PathBuf::from(r"C:\Users")
        );
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\UNC\srv\a")),
            PathBuf::from(r"\\srv\a")
        );
        assert!(same_path(Path::new(r"C:\Users\"), Path::new(r"c:\users")));
    }

    #[test]
    fn localized_names_are_searchable_and_shown() {
        let query = Query::parse("immag").unwrap();
        let real = FileHit {
            path: PathBuf::from(r"Z:\Users\x\Pictures"),
            is_dir: true,
            score: 10,
            name: None,
        };
        let hits = localize(vec![real], &known(), Some(&query), &Filters::default(), 10);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].name.as_deref(), Some("Immagini"));
        assert!(hits[0].score > 10);
        // Not inside another folder's scope, nor with a file type.
        let elsewhere = Filters {
            kind: None,
            folder: Some(PathBuf::from(r"Z:\Users\x\Documents")),
            ..Filters::default()
        };
        assert!(localize(Vec::new(), &known(), Some(&query), &elsewhere, 10).is_empty());
        let pdf = Filters {
            kind: Some(FileFilter::Extension("pdf".into())),
            folder: None,
            ..Filters::default()
        };
        assert!(localize(Vec::new(), &known(), Some(&query), &pdf, 10).is_empty());
    }

    /// `Documents\Immagini` leads to `Pictures`: not shown inside Documents.
    #[test]
    #[ignore = "depends on this machine's user folders"]
    fn junctions_leading_out_of_the_tag_are_hidden() {
        let profile = PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let junction = FileHit {
            path: profile.join(r"Documents\Immagini"),
            is_dir: true,
            score: 10,
            name: None,
        };
        let inside = Filters {
            kind: None,
            folder: Some(profile.join("Documents")),
            ..Filters::default()
        };
        assert!(localize(vec![junction.clone()], &[], None, &inside, 10).is_empty());
        let hits = localize(vec![junction], &[], None, &Filters::default(), 10);
        assert_eq!(hits[0].path, profile.join("Pictures"));
    }

    /// Reads this machine's folders; run with `--ignored --nocapture`.
    #[test]
    #[ignore = "depends on this machine's user folders"]
    fn this_machine() {
        for k in known_folders() {
            eprintln!("{} = {}", k.path.display(), k.name);
        }
        let profile = std::env::var("USERPROFILE").unwrap();
        for name in ["Documenti", "Documents", "OneDrive", r"Documents\Immagini"] {
            let path = Path::new(&profile).join(name);
            eprintln!("{} -> {:?}", path.display(), junction_target(&path));
        }
    }
}
