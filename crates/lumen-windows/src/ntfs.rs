//! Reads the NTFS master file table and follows the USN change journal.
//!
//! * `FSCTL_ENUM_USN_DATA` returns one `USN_RECORD` per MFT entry (name,
//!   id, parent id, attributes) straight from the file system's metadata:
//!   a full drive is listed in seconds without opening a single directory.
//! * `FSCTL_READ_USN_JOURNAL`, with `BytesToWaitFor = 1`, blocks until the
//!   file system logs a change and returns it: creations, deletions and
//!   renames and changes of content reach the index in real time.
//! * The master file table itself, read once before the enumeration,
//!   gives each file's last modification time (see [`NtfsVolume::read_times`]).
//!
//! Opening a volume (`\\.\C:`) requires administrator rights.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use lumen_core::file_date::unix_of_filetime;
use lumen_core::file_index::mft;
use lumen_core::file_index::usn::{
    self, REASON_DATA_CHANGE, REASON_FILE_CREATE, REASON_FILE_DELETE, REASON_RENAME_NEW_NAME,
};
use lumen_core::file_index::{IndexEvent, VolumeId};
use lumen_core::{Error, Result};
use windows::Win32::Foundation::{ERROR_HANDLE_EOF, ERROR_OPERATION_ABORTED, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_BEGIN, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_NO_BUFFERING, FILE_FLAG_SEQUENTIAL_SCAN, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
    OPEN_EXISTING, ReadFile, SetFilePointerEx,
};
use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl};
use windows::Win32::System::Ioctl::{
    FSCTL_ENUM_USN_DATA, FSCTL_GET_NTFS_VOLUME_DATA, FSCTL_QUERY_USN_JOURNAL,
    FSCTL_READ_USN_JOURNAL, MFT_ENUM_DATA_V0, NTFS_VOLUME_DATA_BUFFER, READ_USN_JOURNAL_DATA_V0,
    USN_JOURNAL_DATA_V0,
};
use windows::core::HSTRING;

use crate::com::win_err;
use crate::volumes::DriveInfo;

/// Output buffer size for both IOCTLs (a few thousand records per call).
const BUFFER_WORDS: usize = 128 * 1024; // 1 MiB of u64

/// Bytes of the master file table read at a time.
const MFT_CHUNK: usize = 8 << 20;
/// Alignment of unbuffered volume reads (a multiple of any sector size).
const SECTOR_ALIGN: usize = 4096;

/// A buffer aligned for unbuffered reads.
struct AlignedBuffer {
    storage: Vec<u8>,
    start: usize,
    len: usize,
}

impl AlignedBuffer {
    fn new(len: usize) -> Self {
        let storage = vec![0u8; len + SECTOR_ALIGN];
        let start = storage.as_ptr().align_offset(SECTOR_ALIGN);
        Self {
            storage,
            start,
            len,
        }
    }

    fn get_mut(&mut self, len: usize) -> &mut [u8] {
        &mut self.storage[self.start..self.start + len.min(self.len)]
    }
}

/// Reads `buffer.len()` bytes at `offset` of an unbuffered volume handle.
fn read_at(handle: &OwnedHandle, offset: u64, buffer: &mut [u8]) -> Result<()> {
    let offset = i64::try_from(offset).map_err(|_| Error::Platform("MFT offset".into()))?;
    // SAFETY: `handle` is a live volume handle; no out-pointer is passed.
    unsafe { SetFilePointerEx(raw(handle), offset, None, FILE_BEGIN) }
        .map_err(|e| win_err("SetFilePointerEx", &e))?;
    let mut read = 0u32;
    // SAFETY: the buffer is valid for its length and sector aligned, as
    // FILE_FLAG_NO_BUFFERING requires; the call is synchronous.
    unsafe { ReadFile(raw(handle), Some(buffer), Some(&raw mut read), None) }
        .map_err(|e| win_err("ReadFile($MFT)", &e))?;
    if read as usize == buffer.len() {
        Ok(())
    } else {
        Err(Error::Platform("short read of the MFT".into()))
    }
}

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

    /// Wakes [`Self::follow`] from its wait for the next change, which on a
    /// quiet drive may never come; it then returns. Without effect while
    /// nothing is being read: call it again until the thread has ended.
    pub(crate) fn cancel(&self) {
        // SAFETY: the handle is live; no OVERLAPPED means every pending
        // request on it, whichever thread made it.
        let _ = unsafe { CancelIoEx(raw(&self.handle), None) };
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

    /// The last modification time of every file, in Unix seconds, indexed
    /// by MFT record number (0 = unknown): read straight from the master
    /// file table, a few hundred MB read sequentially, without opening a
    /// file. NTFS keeps the time only there; `FSCTL_ENUM_USN_DATA` lacks it.
    ///
    /// A reader thread fills one buffer while this one parses the other,
    /// so the disk never waits for the parsing.
    pub(crate) fn read_times(&self) -> Result<Vec<u32>> {
        let started = std::time::Instant::now();
        // A handle of its own: the enumeration uses `self.handle` meanwhile.
        let handle = open(
            &format!(r"\\.\{}:", self.drive.letter),
            GENERIC_READ.0,
            FILE_FLAG_NO_BUFFERING | FILE_FLAG_SEQUENTIAL_SCAN,
        )?;
        let mut out = vec![0u64; size_of::<NTFS_VOLUME_DATA_BUFFER>().div_ceil(8)];
        ioctl::<()>(&handle, FSCTL_GET_NTFS_VOLUME_DATA, None, &mut out)
            .map_err(|e| win_err("FSCTL_GET_NTFS_VOLUME_DATA", &e))?;
        // SAFETY: the kernel filled an NTFS_VOLUME_DATA_BUFFER at the start of
        // this 8-byte aligned buffer, which is large enough for it.
        let data = unsafe { out.as_ptr().cast::<NTFS_VOLUME_DATA_BUFFER>().read() };
        let cluster = data.BytesPerCluster as usize;
        let record = data.BytesPerFileRecordSegment as usize;
        let records = usize::try_from(data.MftValidDataLength).unwrap_or(0) / record.max(1);
        if cluster == 0 || record < 512 || !MFT_CHUNK.is_multiple_of(record) {
            return Err(Error::Platform(format!(
                "unexpected NTFS geometry: cluster {cluster}, record {record}"
            )));
        }
        let cluster_u64 = cluster as u64;

        // Record 0 is the $MFT itself: its $DATA runs say where the rest is.
        let first = record.next_multiple_of(cluster).max(SECTOR_ALIGN);
        let mut buffer = AlignedBuffer::new(MFT_CHUNK.max(first));
        let start = u64::try_from(data.MftStartLcn).unwrap_or(0) * cluster_u64;
        let head = buffer.get_mut(first);
        read_at(&handle, start, head)?;
        let head = &mut head[..record];
        if !mft::apply_fixup(head) {
            return Err(Error::Platform("record 0 of the MFT is unreadable".into()));
        }
        let runs = mft::data_runs(head)
            .ok_or_else(|| Error::Platform("the MFT has no data runs".into()))?;

        // The reads, in record order, up to the last valid record.
        let mut reads: Vec<(u64, usize)> = Vec::new();
        let mut planned = 0usize;
        let chunk_clusters = (MFT_CHUNK / cluster).max(1) as u64;
        'plan: for (lcn, clusters) in runs {
            let mut done = 0u64;
            while done < clusters {
                if planned >= records * record {
                    break 'plan;
                }
                let count = chunk_clusters.min(clusters - done);
                let bytes = usize::try_from(count * cluster_u64).unwrap_or(MFT_CHUNK);
                reads.push(((lcn + done) * cluster_u64, bytes));
                planned += bytes;
                done += count;
            }
        }

        let (full_tx, full_rx) = std::sync::mpsc::sync_channel::<(AlignedBuffer, usize)>(1);
        let (empty_tx, empty_rx) = std::sync::mpsc::sync_channel::<AlignedBuffer>(2);
        let _ = empty_tx.send(buffer);
        let _ = empty_tx.send(AlignedBuffer::new(MFT_CHUNK));
        let mut times = vec![0u32; records];
        let mut next_record = 0usize;
        let read = std::thread::scope(|scope| {
            let reader = scope.spawn(move || -> Result<()> {
                for (offset, bytes) in reads {
                    let Ok(mut buffer) = empty_rx.recv() else {
                        break;
                    };
                    read_at(&handle, offset, buffer.get_mut(bytes))?;
                    if full_tx.send((buffer, bytes)).is_err() {
                        break;
                    }
                }
                Ok(())
            });
            for (mut buffer, bytes) in full_rx {
                for rec in buffer.get_mut(bytes).chunks_exact_mut(record) {
                    if next_record >= records {
                        break;
                    }
                    if mft::apply_fixup(rec)
                        && let Some(time) = mft::modified_time(rec)
                    {
                        times[next_record] = unix_of_filetime(time);
                    }
                    next_record += 1;
                }
                let _ = empty_tx.send(buffer);
            }
            reader
                .join()
                .unwrap_or_else(|_| Err(Error::Platform("MFT reader panicked".into())))
        });
        read?;
        log::info!(
            "{}: modification times of {next_record} MFT records read in {:.2?}",
            self.drive.root(),
            started.elapsed()
        );
        Ok(times)
    }

    /// Lists every file and directory of the volume through `emit`, then
    /// returns where the change journal should be followed from. The
    /// modification times are read from the MFT at the same time and sent
    /// in one block after the names, before the end of the scan. `None`:
    /// there is nothing to follow (no journal, or `emit` asked to stop).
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
            return Ok(None);
        }
        let (listed, times) = std::thread::scope(|scope| {
            let times = scope.spawn(|| self.read_times());
            let listed = self.enumerate(cursor, emit);
            (listed, times.join())
        });
        if !listed? {
            return Ok(None);
        }
        match times {
            Ok(Ok(times)) => {
                if !emit(vec![IndexEvent::Times { volume, times }]) {
                    return Ok(None);
                }
            }
            Ok(Err(err)) => log::warn!(
                "{}: no modification times, dates unknown: {err}",
                self.drive.root()
            ),
            Err(_) => log::error!("{}: the MFT time reader panicked", self.drive.root()),
        }
        emit(vec![IndexEvent::Ready { volume }]);
        Ok(cursor)
    }

    /// Sends every name of the MFT through `emit`; false when `emit`
    /// asked to stop.
    fn enumerate(
        &self,
        cursor: Option<JournalCursor>,
        emit: &mut dyn FnMut(Vec<IndexEvent>) -> bool,
    ) -> Result<bool> {
        let volume = self.drive.volume;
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
                    modified: 0,
                    name: r.name,
                })
                .collect();
            total += batch.len();
            if !emit(batch) {
                return Ok(false);
            }
        }
        log::info!(
            "{}: {total} entries read from the MFT in {:.2?}",
            self.drive.root(),
            started.elapsed()
        );
        Ok(true)
    }

    /// Blocks forever, turning journal records into events. Returns when
    /// `emit` returns false or [`Self::cancel`] is called; an error means the
    /// journal can no longer be read (it wrapped or was deleted): the caller
    /// should then rescan.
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
                ReasonMask: REASON_FILE_CREATE
                    | REASON_FILE_DELETE
                    | REASON_RENAME_NEW_NAME
                    | REASON_DATA_CHANGE,
                ReturnOnlyOnClose: 0,
                Timeout: 0,
                // Block until at least one record is available.
                BytesToWaitFor: 1,
                UsnJournalID: cursor.journal_id,
            };
            let len = match ioctl(
                &self.handle,
                FSCTL_READ_USN_JOURNAL,
                Some(&request),
                &mut buffer,
            ) {
                Ok(len) => len,
                // See `cancel`.
                Err(err) if err.code() == ERROR_OPERATION_ABORTED.to_hresult() => return Ok(()),
                Err(err) => return Err(win_err("FSCTL_READ_USN_JOURNAL", &err)),
            };
            let bytes = as_bytes(&buffer, len);
            let Some(next) = bytes.get(..8) else {
                return Err(Error::Platform("short USN journal read".into()));
            };
            cursor.next_usn = i64::from_le_bytes(next.try_into().unwrap_or_default());
            let mut batch: Vec<IndexEvent> = usn::records(&bytes[8..])
                .filter_map(|r| {
                    if r.reason & REASON_FILE_DELETE != 0 {
                        Some(IndexEvent::Remove { volume, id: r.id })
                    } else if r.reason & (REASON_FILE_CREATE | REASON_RENAME_NEW_NAME) != 0 {
                        // A rename keeps the time the file had (0).
                        let created = r.reason & (REASON_FILE_CREATE | REASON_DATA_CHANGE) != 0;
                        Some(IndexEvent::Upsert {
                            volume,
                            id: r.id,
                            parent: r.parent,
                            is_dir: r.is_dir(),
                            modified: if created { unix_of_filetime(r.time) } else { 0 },
                            name: r.name,
                        })
                    } else if r.reason & REASON_DATA_CHANGE != 0 {
                        Some(IndexEvent::Touch {
                            volume,
                            id: r.id,
                            modified: unix_of_filetime(r.time),
                        })
                    } else {
                        None
                    }
                })
                .collect();
            // A file written many times in a row: only its last time counts.
            let mut touched = std::collections::HashSet::new();
            let mut keep = vec![true; batch.len()];
            for (i, event) in batch.iter().enumerate().rev() {
                if let IndexEvent::Touch { id, .. } = event {
                    keep[i] = touched.insert(*id);
                }
            }
            let mut flags = keep.into_iter();
            batch.retain(|_| flags.next().unwrap_or(true));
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
                return Ok(()); // indexed once, or stopped
            };
            match self.follow(cursor, emit) {
                Ok(()) => return Ok(()),
                Err(err) => log::warn!("{}: {err}; rescanning", self.drive.root()),
            }
        }
    }
}
