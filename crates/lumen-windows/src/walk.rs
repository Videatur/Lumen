//! Fallback indexer for when administrator rights are not available: a
//! parallel directory walk with `FindFirstFileExW` (basic info level, large
//! fetch), skipping reparse points to avoid junction loops.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;

use lumen_core::file_date::unix_of_filetime;
use lumen_core::file_index::{IndexEvent, VolumeId};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH, FindClose,
    FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, WIN32_FIND_DATAW,
};
use windows::core::HSTRING;

/// Root directories get id 0; children get fresh ids from a counter.
const ROOT_ID: u64 = 0;

struct Walk<'a> {
    volume: VolumeId,
    exclude: &'a [String],
    next_id: AtomicU64,
    out: Sender<Vec<IndexEvent>>,
}

/// Walks `root`, sending batches of events (one per directory) to `out`.
pub(crate) fn walk(
    volume: VolumeId,
    root: &Path,
    exclude: &[String],
    out: Sender<Vec<IndexEvent>>,
) {
    let path = root.display().to_string();
    if out
        .send(vec![IndexEvent::Volume {
            volume,
            root: ROOT_ID,
            path,
        }])
        .is_err()
    {
        return;
    }
    let walk = Walk {
        volume,
        exclude,
        next_id: AtomicU64::new(ROOT_ID + 1),
        out,
    };
    rayon::scope(|scope| walk.dir(root, ROOT_ID, scope));
    let _ = walk.out.send(vec![IndexEvent::Ready { volume }]);
}

impl Walk<'_> {
    fn excluded(&self, dir: &Path) -> bool {
        let lower = format!("{}\\", dir.display()).to_lowercase();
        self.exclude.iter().any(|e| lower.contains(e.as_str()))
    }

    fn dir<'s>(&'s self, dir: &Path, id: u64, scope: &rayon::Scope<'s>) {
        let pattern = HSTRING::from(dir.join("*").as_os_str());
        let mut data = WIN32_FIND_DATAW::default();
        // SAFETY: `pattern` outlives the call and `data` is a valid
        // WIN32_FIND_DATAW, as FindExInfoBasic requires.
        let Ok(find) = (unsafe {
            FindFirstFileExW(
                &pattern,
                FindExInfoBasic,
                (&raw mut data).cast(),
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_LARGE_FETCH,
            )
        }) else {
            return; // access denied, vanished, ...
        };
        let mut batch = Vec::new();
        loop {
            let len = data
                .cFileName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cFileName.len());
            let name = String::from_utf16_lossy(&data.cFileName[..len]);
            if name != "." && name != ".." {
                let attributes = data.dwFileAttributes;
                let is_dir = attributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
                let child_id = self.next_id.fetch_add(1, Ordering::Relaxed);
                if is_dir && attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                    let child = dir.join(&name);
                    if !self.excluded(&child) {
                        scope.spawn(move |s| self.dir(&child, child_id, s));
                    }
                }
                let written = (u64::from(data.ftLastWriteTime.dwHighDateTime) << 32)
                    | u64::from(data.ftLastWriteTime.dwLowDateTime);
                batch.push(IndexEvent::Upsert {
                    volume: self.volume,
                    id: child_id,
                    parent: id,
                    name,
                    is_dir,
                    modified: unix_of_filetime(written),
                });
            }
            // SAFETY: `find` is the live search handle and `data` a valid out-pointer.
            if unsafe { FindNextFileW(find, &raw mut data) }.is_err() {
                break;
            }
        }
        // SAFETY: closes the handle returned by FindFirstFileExW exactly once.
        let _ = unsafe { FindClose(find) };
        if !batch.is_empty() {
            let _ = self.out.send(batch);
        }
    }
}
