//! Guards for the parts of Lumen that run with more rights than the user:
//! the `Lumen Index` service (`SYSTEM`) and the elevated setup.
//!
//! * Folders they write to are made admin-only ([`protect_admin_dir`]): a
//!   folder an ordinary user created beforehand (in `%ProgramData%` anyone
//!   may create one, and owns it) could hold a junction or a symbolic link
//!   that turns a log rotation into a write anywhere on the disk.
//! * Well-known folders come from the shell ([`known_folder`]), never from
//!   environment variables, which every user can override for their own
//!   processes in `HKCU\Environment` (elevated ones included).
//! * DLLs are loaded from `System32` only ([`harden_dll_search`]), so a DLL
//!   placed next to `lumen.exe` (in `Downloads`, say) is never loaded.

use std::os::windows::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use lumen_core::{Error, Result};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation, IsWellKnownSid,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser, WinBuiltinAdministratorsSid,
    WinLocalSystemSid,
};
use windows::Win32::Storage::FileSystem::{CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT};
use windows::Win32::System::LibraryLoader::{
    LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{FOLDERID_ProgramData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{GUID, HSTRING, PWSTR};

use crate::com::{take_co_string, win_err};

/// `SYSTEM` and administrators: full control; users: read and execute.
/// Protected: nothing is inherited from the parent folder. Inherited by
/// every file and folder created inside.
const ADMIN_ONLY_SDDL: &str = "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;BU)";

/// Loads DLLs from `System32` only, for this process. Call first thing in
/// `main`; the static imports are covered by `/DEPENDENTLOADFLAG` (see
/// `build.rs` of the `lumen` crate).
pub fn harden_dll_search() {
    // SAFETY: plain FFI call with a valid flag.
    if let Err(err) = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } {
        log::warn!("SetDefaultDllDirectories: {err}");
    }
}

/// The path of a known folder (`FOLDERID_ProgramFiles`, …).
pub(crate) fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: valid known-folder id; the returned string is ours.
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: SHGetKnownFolderPath allocates with CoTaskMemAlloc.
    unsafe { take_co_string(path) }.map(PathBuf::from)
}

/// A security descriptor made from SDDL, freed when dropped.
pub(crate) struct Descriptor(pub(crate) PSECURITY_DESCRIPTOR);

impl Descriptor {
    pub(crate) fn from_sddl(sddl: &str) -> Result<Self> {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: valid SDDL string and out-pointer; freed in Drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(sddl),
                SDDL_REVISION_1,
                &raw mut descriptor,
                None,
            )
        }
        .map_err(|e| win_err("ConvertStringSecurityDescriptorToSecurityDescriptorW", &e))?;
        Ok(Self(descriptor))
    }

    pub(crate) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(0),
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }

    fn dacl(&self) -> Result<*mut ACL> {
        let mut present = false.into();
        let mut defaulted = false.into();
        let mut dacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: the descriptor is valid; every out-pointer is valid.
        unsafe {
            GetSecurityDescriptorDacl(self.0, &raw mut present, &raw mut dacl, &raw mut defaulted)
        }
        .map_err(|e| win_err("GetSecurityDescriptorDacl", &e))?;
        Ok(dacl)
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: allocated with LocalAlloc by the conversion above.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

/// Runs `check` on the owner of `path`.
fn with_owner(path: &Path, check: impl FnOnce(PSID) -> bool) -> Result<bool> {
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: valid path and out-pointers; the descriptor is freed below
    // and `owner` points into it.
    let status = unsafe {
        GetNamedSecurityInfoW(
            &HSTRING::from(path.as_os_str()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&raw mut owner),
            None,
            None,
            None,
            &raw mut descriptor,
        )
    };
    if status.is_err() {
        return Err(Error::Platform(format!(
            "GetNamedSecurityInfoW({}): {}",
            path.display(),
            windows::core::Error::from(status.to_hresult())
        )));
    }
    // `owner` is a valid SID inside `descriptor`, still alive.
    let ok = check(owner);
    // SAFETY: allocated with LocalAlloc by GetNamedSecurityInfoW.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    Ok(ok)
}

/// Whether `owner` is `SYSTEM` or the administrators.
fn is_admin_sid(owner: PSID) -> bool {
    // SAFETY: `owner` is a valid SID (see the callers).
    unsafe {
        IsWellKnownSid(owner, WinLocalSystemSid).as_bool()
            || IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool()
    }
}

/// `NT SERVICE\TrustedInstaller`, owner of the files Windows installs.
const TRUSTED_INSTALLER_SID: &str =
    "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

/// True if `path` is owned by `SYSTEM` or by the administrators.
fn owned_by_admins(path: &Path) -> Result<bool> {
    with_owner(path, is_admin_sid)
}

/// True if `path` belongs to the user this process runs as, `SYSTEM`, the
/// administrators or `TrustedInstaller`: not to another ordinary user,
/// who could have planted it in a folder everyone may write to (in
/// `%ProgramData%`, at the root of a second disk). False when the owner
/// cannot be read.
pub(crate) fn owned_by_trusted(path: &Path) -> bool {
    let user = current_user_sid();
    with_owner(path, |owner| {
        is_admin_sid(owner)
            || sid_string(owner)
                .is_some_and(|sid| sid == TRUSTED_INSTALLER_SID || Some(&sid) == user.as_ref())
    })
    .unwrap_or_else(|err| {
        log::info!("owner of {} not read: {err}", path.display());
        false
    })
}

/// Creates `path` (and its missing parents) as a folder only `SYSTEM` and
/// the administrators can change, or makes an existing one so. A
/// junction, symbolic link or file in its place, or a folder some other
/// user owns, is deleted first. Needs administrator rights.
pub(crate) fn protect_admin_dir(path: &Path) -> Result<()> {
    let descriptor = Descriptor::from_sddl(ADMIN_ONLY_SDDL)?;
    if let Some(parent) = path.parent()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| Error::Platform(format!("cannot create {}: {e}", parent.display())))?;
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        let reparse = meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
        let suspicious = reparse || !meta.is_dir() || !owned_by_admins(path)?;
        if suspicious {
            log::warn!(
                "{} was not created by Lumen's setup; replacing it",
                path.display()
            );
            // Neither call follows a junction or link: only it goes.
            let removed = if reparse && meta.is_dir() {
                std::fs::remove_dir(path)
            } else if meta.is_dir() {
                std::fs::remove_dir_all(path)
            } else {
                std::fs::remove_file(path)
            };
            removed
                .map_err(|e| Error::Platform(format!("cannot remove {}: {e}", path.display())))?;
        }
    }
    let wide = HSTRING::from(path.as_os_str());
    if path.exists() {
        // Ours already: make sure nobody else can write to it.
        // SAFETY: valid path; the DACL lives inside `descriptor`.
        let status = unsafe {
            SetNamedSecurityInfoW(
                &wide,
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(descriptor.dacl()?),
                None,
            )
        };
        if status.is_err() {
            return Err(Error::Platform(format!(
                "SetNamedSecurityInfoW({}): {}",
                path.display(),
                windows::core::Error::from(status.to_hresult())
            )));
        }
    } else {
        let attributes = descriptor.attributes();
        // SAFETY: valid path; `attributes` and its descriptor outlive the call.
        unsafe { CreateDirectoryW(&wide, Some(&raw const attributes)) }
            .map_err(|e| win_err("CreateDirectoryW", &e))?;
    }
    Ok(())
}

/// Opening a pipe with this: its server may identify the caller but never
/// act as it ([`std::os::windows::fs::OpenOptionsExt::security_qos_flags`]
/// with `SECURITY_IDENTIFICATION`). A process that squatted a pipe name
/// cannot borrow the rights of the client that connects to it.
pub(crate) const PIPE_CLIENT_QOS: u32 = 0x0001_0000;

/// `%ProgramData%\Lumen\logs`, made admin-only (with its parent) so the
/// service, running as `SYSTEM`, can rotate its log there safely.
pub fn service_log_dir() -> Result<PathBuf> {
    let base = known_folder(&FOLDERID_ProgramData)
        .ok_or_else(|| Error::Platform("no ProgramData folder".into()))?
        .join("Lumen");
    let logs = base.join("logs");
    protect_admin_dir(&base)?;
    protect_admin_dir(&logs)?;
    Ok(logs)
}

/// The SID of the user this process runs as (`S-1-5-21-…`).
pub(crate) fn current_user_sid() -> Option<String> {
    let mut token = windows::Win32::Foundation::HANDLE::default();
    // SAFETY: the pseudo-handle of the current process is always valid.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.ok()?;
    // SAFETY: OpenProcessToken succeeded, so we own `token`.
    let token = unsafe {
        <std::os::windows::io::OwnedHandle as std::os::windows::io::FromRawHandle>::from_raw_handle(
            token.0,
        )
    };
    let raw = windows::Win32::Foundation::HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(
        &token,
    ));
    let mut buffer = vec![0u64; 64];
    let mut needed = 0u32;
    // SAFETY: the buffer is 8-byte aligned and its size in bytes is given.
    unsafe {
        GetTokenInformation(
            raw,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            u32::try_from(buffer.len() * 8).unwrap_or(0),
            &raw mut needed,
        )
    }
    .ok()?;
    // SAFETY: GetTokenInformation filled a TOKEN_USER at the buffer's start.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    sid_string(user.User.Sid)
}

/// `sid` written as `S-1-…`.
fn sid_string(sid: PSID) -> Option<String> {
    let mut text = PWSTR::null();
    // SAFETY: `sid` is a valid SID; the string is freed below.
    unsafe { ConvertSidToStringSidW(sid, &raw mut text) }.ok()?;
    // SAFETY: a NUL-terminated string from ConvertSidToStringSidW.
    let result = unsafe { text.to_string() }.ok();
    // SAFETY: allocated with LocalAlloc by ConvertSidToStringSidW.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    result
}

/// `text` if it is a SID in canonical form (`S-1-5-21-…`): it is then safe
/// to put in an SDDL string.
pub(crate) fn valid_sid(text: &str) -> Option<String> {
    let well_formed = text.len() <= 184
        && text.starts_with("S-1-")
        && text
            .bytes()
            .skip(2)
            .all(|b| b.is_ascii_digit() || b == b'-')
        && !text.contains("--")
        && !text.ends_with('-');
    if !well_formed {
        return None;
    }
    let mut sid = PSID::default();
    // SAFETY: valid string; the SID is freed below.
    unsafe {
        windows::Win32::Security::Authorization::ConvertStringSidToSidW(
            &HSTRING::from(text),
            &raw mut sid,
        )
    }
    .ok()?;
    let canonical = sid_string(sid);
    // SAFETY: allocated with LocalAlloc by ConvertStringSidToSidW.
    unsafe { LocalFree(Some(HLOCAL(sid.0))) };
    canonical
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sids_are_checked() {
        assert_eq!(valid_sid("S-1-5-18").as_deref(), Some("S-1-5-18"));
        assert!(valid_sid("S-1-5-18)(A;;GA;;;WD").is_none());
        assert!(valid_sid("IU").is_none());
        assert!(valid_sid("S-1-").is_none());
    }

    #[test]
    fn owners() {
        // Written by this process: owned by its user (or, elevated, by the
        // administrators).
        let file = std::env::temp_dir().join(format!("lumen-owner-{}.txt", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        assert!(owned_by_trusted(&file));
        std::fs::remove_file(&file).unwrap();
        // Windows' own files.
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        assert!(owned_by_trusted(
            &Path::new(&system).join(r"System32\kernel32.dll")
        ));
        assert!(!owned_by_trusted(Path::new(r"C:\no\such\file.exe")));
    }
}
