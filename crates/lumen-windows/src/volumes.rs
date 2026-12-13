//! Fixed drives and their file systems.

use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::core::HSTRING;

use lumen_core::file_index::VolumeId;

/// `GetDriveTypeW` result for a fixed (non-removable) disk.
const DRIVE_FIXED: u32 = 3;

#[derive(Debug, Clone)]
pub(crate) struct DriveInfo {
    pub(crate) volume: VolumeId,
    pub(crate) letter: char,
    pub(crate) is_ntfs: bool,
}

impl DriveInfo {
    /// `C:\`
    pub(crate) fn root(&self) -> String {
        format!("{}:\\", self.letter)
    }
}

/// Every fixed drive, e.g. `C:` and `D:` (no USB sticks, no network shares).
pub(crate) fn fixed_drives() -> Vec<DriveInfo> {
    // SAFETY: no arguments.
    let mask = unsafe { GetLogicalDrives() };
    (0u8..26)
        .filter(|bit| mask & (1 << bit) != 0)
        .filter_map(|bit| {
            let letter = char::from(b'A' + bit);
            let root = HSTRING::from(format!("{letter}:\\"));
            // SAFETY: `root` is a valid NUL-terminated path for the call.
            if unsafe { GetDriveTypeW(&root) } != DRIVE_FIXED {
                return None;
            }
            let mut fs_name = [0u16; 32];
            // SAFETY: the buffer outlives the call and its length is passed by the slice.
            let ok =
                unsafe { GetVolumeInformationW(&root, None, None, None, None, Some(&mut fs_name)) }
                    .is_ok();
            let len = fs_name
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(fs_name.len());
            Some(DriveInfo {
                volume: bit,
                letter,
                is_ntfs: ok && String::from_utf16_lossy(&fs_name[..len]) == "NTFS",
            })
        })
        .collect()
}
