//! Facts shown in the preview panel: the shell's localized type name,
//! size, creation and modification time (local), the file version of
//! executables, and the target of shortcuts.

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use lumen_core::Result;
use lumen_core::platform::FileInspector;
use lumen_core::preview::{FileDetails, LocalTime};
use lumen_core::util::is_remote_path;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_FLAGS_AND_ATTRIBUTES, GetFileAttributesExW,
    GetFileExInfoStandard, GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO,
    VerQueryValueW, WIN32_FILE_ATTRIBUTE_DATA,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHFILEINFOW, SHGFI_TYPENAME, SHGetFileInfoW, SLGP_RAWPATH, ShellLink,
};
use windows::core::{HSTRING, Interface as _, w};

use crate::com::ComGuard;

/// Reads file details through the shell (type name, shortcut target,
/// version information).
#[derive(Debug, Default, Clone, Copy)]
pub struct ShellFileInspector;

impl FileInspector for ShellFileInspector {
    fn details(&self, path: &Path) -> Result<FileDetails> {
        let _com = ComGuard::apartment()?;
        let is_shortcut = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        let target = if is_shortcut {
            shortcut_target(path)
        } else {
            None
        };
        // A shortcut is described by what it points to.
        let subject = target.as_deref().unwrap_or(path);
        let wide = HSTRING::from(subject);

        let mut details = FileDetails {
            type_name: type_name(&wide),
            target: target.clone(),
            ..FileDetails::default()
        };
        let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
        // SAFETY: `wide` is NUL-terminated; `data` is the structure the
        // standard info level writes.
        let found = unsafe {
            GetFileAttributesExW(
                &wide,
                GetFileExInfoStandard,
                (&raw mut data).cast::<c_void>(),
            )
        };
        if found.is_ok() {
            if data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0 {
                details.size =
                    Some(u64::from(data.nFileSizeHigh) << 32 | u64::from(data.nFileSizeLow));
            }
            details.created = local_time(data.ftCreationTime);
            details.modified = local_time(data.ftLastWriteTime);
        }
        let is_binary = subject
            .extension()
            .is_some_and(|e| ["exe", "dll"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        if is_binary {
            details.version = file_version(&wide);
        }
        Ok(details)
    }
}

/// "Documento PDF", "Cartella di file"...
fn type_name(path: &HSTRING) -> Option<String> {
    let mut info = SHFILEINFOW::default();
    let size = u32::try_from(size_of::<SHFILEINFOW>()).ok()?;
    // SAFETY: `info` is writable and `size` bytes long; `path` is
    // NUL-terminated. With SHGFI_TYPENAME no icon handle is returned.
    let ok = unsafe {
        SHGetFileInfoW(
            path,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&raw mut info),
            size,
            SHGFI_TYPENAME,
        )
    };
    let len = info
        .szTypeName
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(info.szTypeName.len());
    let name = String::from_utf16_lossy(&info.szTypeName[..len]);
    (ok != 0 && !name.is_empty()).then_some(name)
}

/// Converts seconds since the Unix epoch to the local time zone.
pub fn local_time_of(unix_seconds: i64) -> Option<LocalTime> {
    // 100 ns intervals since 1601-01-01.
    const EPOCH_DIFFERENCE: i64 = 11_644_473_600;
    let ticks = u64::try_from(
        unix_seconds
            .checked_add(EPOCH_DIFFERENCE)?
            .checked_mul(10_000_000)?,
    )
    .ok()?;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the two halves of a FILETIME"
    )]
    local_time(FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    })
}

/// Converts a UTC file time to the local time zone.
fn local_time(time: FILETIME) -> Option<LocalTime> {
    if time.dwHighDateTime == 0 && time.dwLowDateTime == 0 {
        return None;
    }
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: plain conversions between stack structures.
    unsafe {
        FileTimeToSystemTime(&raw const time, &raw mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &raw const utc, &raw mut local).ok()?;
    }
    Some(LocalTime {
        year: local.wYear,
        month: u8::try_from(local.wMonth).ok()?,
        day: u8::try_from(local.wDay).ok()?,
        hour: u8::try_from(local.wHour).ok()?,
        minute: u8::try_from(local.wMinute).ok()?,
    })
}

/// The name a program gives itself ("Google Chrome" for `chrome.exe`):
/// the `FileDescription` of its version resource, remembered for the life
/// of the process; `None` without one.
pub fn app_display_name(exe: &str) -> Option<String> {
    static NAMES: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Mutex::default);
    if is_remote_path(exe) {
        return None;
    }
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    names
        .entry(exe.to_owned())
        .or_insert_with(|| file_description(&HSTRING::from(exe)))
        .clone()
}

fn file_description(path: &HSTRING) -> Option<String> {
    // SAFETY: `path` is NUL-terminated.
    let size = unsafe { GetFileVersionInfoSizeW(path, None) };
    if size == 0 {
        return None;
    }
    let mut block = vec![0u8; size as usize];
    // SAFETY: `block` is `size` bytes as the API asked.
    unsafe { GetFileVersionInfoW(path, None, size, block.as_mut_ptr().cast()) }.ok()?;
    // The first language and code page listed, then US English.
    let mut languages = vec![(0x0409u16, 0x04b0u16), (0x0409, 0x04e4)];
    let mut pointer: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: VerQueryValueW returns a pointer into `block`, read at once.
    unsafe {
        if VerQueryValueW(
            block.as_ptr().cast(),
            w!("\\VarFileInfo\\Translation"),
            &raw mut pointer,
            &raw mut len,
        )
        .as_bool()
            && !pointer.is_null()
            && len >= 4
        {
            let pair = pointer.cast::<[u16; 2]>().read_unaligned();
            languages.insert(0, (pair[0], pair[1]));
        }
    }
    languages.into_iter().find_map(|(language, code_page)| {
        let key = HSTRING::from(format!(
            "\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription"
        ));
        let mut pointer: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        // SAFETY: as above; `len` counts UTF-16 characters, the NUL included.
        let text = unsafe {
            if !VerQueryValueW(block.as_ptr().cast(), &key, &raw mut pointer, &raw mut len)
                .as_bool()
                || pointer.is_null()
                || len == 0
            {
                return None;
            }
            std::slice::from_raw_parts(pointer.cast::<u16>(), len as usize)
        };
        let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        let name = String::from_utf16_lossy(&text[..end]).trim().to_owned();
        (!name.is_empty()).then_some(name)
    })
}

/// `1.95.3` from the executable's version resource (trailing `.0` parts
/// dropped, at least two parts kept).
fn file_version(path: &HSTRING) -> Option<String> {
    // SAFETY: `path` is NUL-terminated.
    let size = unsafe { GetFileVersionInfoSizeW(path, None) };
    if size == 0 {
        return None;
    }
    let mut block = vec![0u8; size as usize];
    let mut fixed: *mut c_void = std::ptr::null_mut();
    let mut fixed_len = 0u32;
    // SAFETY: `block` is `size` bytes as the API asked; VerQueryValueW
    // returns a pointer into `block`, read before `block` is dropped.
    let version = unsafe {
        GetFileVersionInfoW(path, None, size, block.as_mut_ptr().cast()).ok()?;
        if !VerQueryValueW(
            block.as_ptr().cast(),
            w!("\\"),
            &raw mut fixed,
            &raw mut fixed_len,
        )
        .as_bool()
            || fixed.is_null()
            || (fixed_len as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        fixed.cast::<VS_FIXEDFILEINFO>().read_unaligned()
    };
    let parts = [
        version.dwFileVersionMS >> 16,
        version.dwFileVersionMS & 0xffff,
        version.dwFileVersionLS >> 16,
        version.dwFileVersionLS & 0xffff,
    ];
    let keep = parts
        .iter()
        .rposition(|&p| p != 0)
        .map_or(2, |i| (i + 1).max(2));
    Some(
        parts[..keep]
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join("."),
    )
}

/// The target and the icon file of a `.lnk` shortcut, as written in it
/// (nothing is resolved or read but the shortcut itself). COM must be
/// initialised on this thread.
pub(crate) fn shortcut_paths(path: &Path) -> Option<(String, String)> {
    let text = |buffer: &[u16]| {
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..len])
    };
    // SAFETY: COM is initialised on this thread (caller); the buffers are
    // writable and their lengths are passed along.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(path), STGM_READ)
            .ok()?;
        let mut target = [0u16; 1024];
        // SLGP_RAWPATH: as stored, without resolving anything.
        let _ = link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32);
        let mut icon = [0u16; 1024];
        let mut index = 0i32;
        let _ = link.GetIconLocation(&mut icon, &raw mut index);
        Some((text(&target), text(&icon)))
    }
}

/// The file a `.lnk` shortcut points to, if it still exists. A target on
/// the network is not looked at (see [`is_remote_path`]).
fn shortcut_target(path: &Path) -> Option<PathBuf> {
    let (target, _) = shortcut_paths(path)?;
    if target.is_empty() || is_remote_path(&target) {
        return None;
    }
    let target = PathBuf::from(target);
    target.exists().then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_a_system_executable() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let details = ShellFileInspector
            .details(Path::new(&format!(r"{root}\explorer.exe")))
            .unwrap();
        assert!(details.size.unwrap() > 0);
        assert!(details.modified.is_some());
        assert!(details.type_name.is_some());
        assert!(details.version.unwrap().contains('.'));
    }

    #[test]
    fn folders_have_no_size() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let details = ShellFileInspector.details(Path::new(&root)).unwrap();
        assert_eq!(details.size, None);
        assert!(details.type_name.is_some());
    }
}
