//! Fixed drives and their file systems.

use std::path::Path;

use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows::core::HSTRING;

use lumen_core::file_index::VolumeId;

/// `GetDriveTypeW` result for a fixed (non-removable) disk.
const DRIVE_FIXED: u32 = 3;
/// `GetDriveTypeW` result for a drive mapped to a network share.
const DRIVE_REMOTE: u32 = 4;

/// Whether `path` is an absolute path on a local drive (`D:\…`): not a UNC
/// or device path, and not on a drive mapped to a network share. Paths read
/// from other programs' records are checked with this before Lumen touches
/// them: merely reading `\\server\share` (or a mapped share) sends the
/// user's NTLM credentials to that server.
pub(crate) fn is_local_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    if lumen_core::util::is_remote_path(&text)
        || bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'\\' | b'/')
    {
        return false;
    }
    let root = HSTRING::from(format!("{}:\\", char::from(bytes[0])));
    // SAFETY: `root` is a valid NUL-terminated path for the call.
    let kind = unsafe { GetDriveTypeW(&root) };
    kind != DRIVE_REMOTE
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_paths() {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        assert!(is_local_path(Path::new(&windows)));
        for remote in [
            r"\\server\share\x",
            "//server/share/x",
            r"\\?\UNC\server\share",
            r"\??\UNC\server\share",
            r"Games\x",
            "C:",
            "",
        ] {
            assert!(!is_local_path(Path::new(remote)), "{remote}");
        }
    }
}
