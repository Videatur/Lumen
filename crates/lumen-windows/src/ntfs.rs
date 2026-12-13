//! Reads the NTFS master file table and follows the USN change journal.
//!
//! * `FSCTL_ENUM_USN_DATA` returns one `USN_RECORD` per MFT entry (name,
//!   id, parent id, attributes) straight from the file system's metadata:
//!   a full drive is listed in seconds without opening a single directory.
//! * `FSCTL_READ_USN_JOURNAL`, with `BytesToWaitFor = 1`, blocks until the
//!   file system logs a change and returns it: creations, deletions and
//!   renames reach the index in real time.
//!
//! Opening a volume (`\\.\C:`) requires administrator rights.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use lumen_core::file_index::usn::{
    self, REASON_FILE_CREATE, REASON_FILE_DELETE, REASON_RENAME_NEW_NAME,
};
use lumen_core::file_index::{IndexEvent, VolumeId};
use lumen_core::{Error, Result};
use windows::Win32::Foundation::{ERROR_HANDLE_EOF, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
    OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    FSCTL_ENUM_USN_DATA, FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_USN_JOURNAL, MFT_ENUM_DATA_V0,
    READ_USN_JOURNAL_DATA_V0, USN_JOURNAL_DATA_V0,
};
use windows::core::HSTRING;

use crate::com::win_err;
use crate::volumes::DriveInfo;

/// Output buffer size for both IOCTLs (a few thousand records per call).
const BUFFER_WORDS: usize = 128 * 1024; // 1 MiB of u64

/// Where to resume reading the change journal after the initial scan.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JournalCursor {
    journal_id: u64,
    next_usn: i64,
}

/// An open NTFS volume.
pub(crate) struct NtfsVolume {
    drive: DriveInfo,
    handle: OwnedHandle,
    root_id: u64,
}

fn open(path: &str, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Result<OwnedHandle> {
    let path_w = HSTRING::from(path);
    // SAFETY: `path_w` outlives the call; no security attributes or template.
    let handle = unsafe {
        CreateFileW(
            &path_w,
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
    }
    .map_err(|e| win_err(&format!("CreateFileW({path})"), &e))?;
    // SAFETY: CreateFileW succeeded, so we own the handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

/// Calls `DeviceIoControl` with a plain-data input struct and the shared
/// output buffer; returns the number of bytes written.
fn ioctl<T>(
    handle: &OwnedHandle,
    code: u32,
    input: Option<&T>,
    out: &mut [u64],
) -> windows::core::Result<usize> {
    let mut returned = 0u32;
    let (in_ptr, in_len) = input.map_or((None, 0), |i| {
        (
            Some(std::ptr::from_ref(i).cast::<core::ffi::c_void>()),
            u32::try_from(size_of::<T>()).unwrap_or(0),
        )
    });
    // SAFETY: the input pointer/length describe a live `T`; the output
    // buffer is valid, 8-byte aligned (as USN records require) and its
    // byte length is passed; the call is synchronous (no OVERLAPPED).
    unsafe {
        DeviceIoControl(
            raw(handle),
            code,
            in_ptr,
            in_len,
            Some(out.as_mut_ptr().cast()),
            u32::try_from(size_of_val(out)).unwrap_or(u32::MAX),
            Some(&raw mut returned),
            None,
        )
    }?;
    Ok(returned as usize)
}

fn as_bytes(words: &[u64], len: usize) -> &[u8] {
    // SAFETY: any u64 buffer is a valid byte buffer of 8x the length, and
    // `len` (bytes written by the kernel) never exceeds it.
    let bytes =
        unsafe { std::slice::from_raw_parts(words.as_ptr().cast::<u8>(), size_of_val(words)) };
    &bytes[..len.min(bytes.len())]
}

impl NtfsVolume {
    pub(crate) fn open(drive: DriveInfo) -> Result<Self> {
        let handle = open(
            &format!(r"\\.\{}:", drive.letter),
            GENERIC_READ.0,
            FILE_FLAGS_AND_ATTRIBUTES(0),
        )?;
        // The root directory's id is the parent id of top-level entries.
        let root = open(&drive.root(), 0, FILE_FLAG_BACKUP_SEMANTICS)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `root` is a live handle and `info` a valid out-pointer.
        unsafe { GetFileInformationByHandle(raw(&root), &raw mut info) }
            .map_err(|e| win_err("GetFileInformationByHandle(root)", &e))?;
        let root_id = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
        Ok(Self {
            drive,
            handle,
            root_id,
        })
    }

    pub(crate) fn volume(&self) -> VolumeId {
        self.drive.volume
    }

    /// `C:\` and so on.
    pub(crate) fn root(&self) -> String {
        self.drive.root()
    }

    fn query_journal(&self) -> Option<JournalCursor> {
        let mut out = vec![0u64; size_of::<USN_JOURNAL_DATA_V0>().div_ceil(8)];
        match ioctl::<()>(&self.handle, FSCTL_QUERY_USN_JOURNAL, None, &mut out) {
            Ok(_) => {
                // SAFETY: the kernel filled a USN_JOURNAL_DATA_V0 at the start
                // of this 8-byte aligned buffer, which is large enough for it.
                let data = unsafe { out.as_ptr().cast::<USN_JOURNAL_DATA_V0>().read() };
                Some(JournalCursor {
                    journal_id: data.UsnJournalID,
                    next_usn: data.NextUsn,
                })
            }
            Err(err) => {
                log::warn!(
                    "{}: no USN journal, no live updates: {err}",
                    self.drive.root()
                );
                None
            }
        }
    }

    /// Lists every file and directory of the volume through `emit`, then
    /// returns where the change journal should be followed from.
    pub(crate) fn scan(
        &self,
        emit: &mut dyn FnMut(Vec<IndexEvent>) -> bool,
    ) -> Result<Option<JournalCursor>> {
        let volume = self.drive.volume;
        let cursor = self.query_journal();
        if !emit(vec![IndexEvent::Volume {
            volume,
            root: self.root_id,
            path: self.drive.root(),
        }]) {
            return Ok(cursor);
        }
        let mut request = MFT_ENUM_DATA_V0 {
            StartFileReferenceNumber: 0,
            LowUsn: 0,
            HighUsn: cursor.map_or(i64::MAX, |c| c.next_usn),
        };
        let mut buffer = vec![0u64; BUFFER_WORDS];
        let mut total = 0usize;
        let started = std::time::Instant::now();
        loop {
            let len = match ioctl(
                &self.handle,
                FSCTL_ENUM_USN_DATA,
                Some(&request),
                &mut buffer,
            ) {
                Ok(len) => len,
                Err(err) if err.code() == ERROR_HANDLE_EOF.to_hresult() => break,
                Err(err) => return Err(win_err("FSCTL_ENUM_USN_DATA", &err)),
            };
            let bytes = as_bytes(&buffer, len);
            let Some(next) = bytes.get(..8) else { break };
            request.StartFileReferenceNumber =
                u64::from_le_bytes(next.try_into().unwrap_or_default());
            let batch: Vec<IndexEvent> = usn::records(&bytes[8..])
                .filter(|r| {
                    r.id != self.root_id && !(r.parent == self.root_id && r.name.starts_with('$'))
                })
                .map(|r| IndexEvent::Upsert {
                    volume,
                    id: r.id,
                    parent: r.parent,
                    is_dir: r.is_dir(),
                    name: r.name,
                })
                .collect();
            total += batch.len();
            if !emit(batch) {
                return Ok(cursor);
            }
        }
        emit(vec![IndexEvent::Ready { volume }]);
        log::info!(
            "{}: {total} entries read from the MFT in {:.2?}",
            self.drive.root(),
            started.elapsed()
        );
        Ok(cursor)
    }

    /// Blocks forever, turning journal records into events. Returns when
    /// `emit` returns false or the journal can no longer be read (it
    /// wrapped or was deleted): the caller should then rescan.
    pub(crate) fn follow(
        &self,
        mut cursor: JournalCursor,
        emit: &mut dyn FnMut(Vec<IndexEvent>) -> bool,
    ) -> Result<()> {
        let volume = self.drive.volume;
        let mut buffer = vec![0u64; BUFFER_WORDS];
        log::info!(
            "{}: following the USN journal from USN {}",
            self.drive.root(),
            cursor.next_usn
        );
        let mut changes = 0u64;
        loop {
            let request = READ_USN_JOURNAL_DATA_V0 {
                StartUsn: cursor.next_usn,
                ReasonMask: REASON_FILE_CREATE | REASON_FILE_DELETE | REASON_RENAME_NEW_NAME,
                ReturnOnlyOnClose: 0,
                Timeout: 0,
                // Block until at least one record is available.
                BytesToWaitFor: 1,
                UsnJournalID: cursor.journal_id,
            };
            let len = ioctl(
                &self.handle,
                FSCTL_READ_USN_JOURNAL,
                Some(&request),
                &mut buffer,
            )
            .map_err(|e| win_err("FSCTL_READ_USN_JOURNAL", &e))?;
            let bytes = as_bytes(&buffer, len);
            let Some(next) = bytes.get(..8) else {
                return Err(Error::Platform("short USN journal read".into()));
            };
            cursor.next_usn = i64::from_le_bytes(next.try_into().unwrap_or_default());
            let batch: Vec<IndexEvent> = usn::records(&bytes[8..])
                .filter_map(|r| {
                    if r.reason & REASON_FILE_DELETE != 0 {
                        Some(IndexEvent::Remove { volume, id: r.id })
                    } else if r.reason & (REASON_FILE_CREATE | REASON_RENAME_NEW_NAME) != 0 {
                        Some(IndexEvent::Upsert {
                            volume,
                            id: r.id,
                            parent: r.parent,
                            is_dir: r.is_dir(),
                            name: r.name,
                        })
                    } else {
                        None
                    }
                })
                .collect();
            if batch.is_empty() {
                continue;
            }
            changes += batch.len() as u64;
            log::debug!(
                "{}: {} change(s), {changes} so far",
                self.drive.root(),
                batch.len()
            );
            if !emit(batch) {
                return Ok(());
            }
        }
    }

    /// Scans, then follows the journal; rescans if the journal is lost.
    /// Returns only when `emit` returns false or the volume fails.
    pub(crate) fn run(&self, emit: &mut dyn FnMut(Vec<IndexEvent>) -> bool) -> Result<()> {
        loop {
            let Some(cursor) = self.scan(emit)? else {
                return Ok(()); // indexed once, no journal to follow
            };
            match self.follow(cursor, emit) {
                Ok(()) => return Ok(()),
                Err(err) => log::warn!("{}: {err}; rescanning", self.drive.root()),
            }
        }
    }
}
