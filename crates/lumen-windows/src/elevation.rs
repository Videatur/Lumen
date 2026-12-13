//! Administrator rights: detection and starting an elevated helper.

use std::os::windows::io::{FromRawHandle as _, OwnedHandle};

use lumen_core::{Error, Result};
use windows::Win32::Foundation::{ERROR_CANCELLED, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, w};

use crate::com::{ComGuard, win_err};

/// True if this process runs with an elevated (administrator) token.
pub fn is_elevated() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo-handle of the current process is always valid and
    // `token` is a valid out-pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.is_err() {
        return false;
    }
    // SAFETY: OpenProcessToken succeeded, so we own `token`.
    let token = unsafe { OwnedHandle::from_raw_handle(token.0) };
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0u32;
    // SAFETY: the buffer is a TOKEN_ELEVATION of the size passed.
    let ok = unsafe {
        GetTokenInformation(
            HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&token)),
            TokenElevation,
            Some((&raw mut elevation).cast()),
            u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or(0),
            &raw mut returned,
        )
    }
    .is_ok();
    ok && elevation.TokenIsElevated != 0
}

/// Starts this executable elevated (UAC prompt) with `args`, hidden.
/// Returns `Ok(None)` if the user refused the prompt.
pub(crate) fn spawn_self_elevated(args: &str) -> Result<Option<OwnedHandle>> {
    // ShellExecuteEx may use COM (shell extensions, the UAC broker).
    let _com = ComGuard::apartment()?;
    let exe = std::env::current_exe().map_err(|e| Error::Platform(format!("current_exe: {e}")))?;
    let exe = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0),
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: windows::core::PCWSTR(exe.as_ptr()),
        lpParameters: windows::core::PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: `info` is fully initialised and its strings outlive the call.
    match unsafe { ShellExecuteExW(&raw mut info) } {
        Ok(()) if !info.hProcess.is_invalid() => {
            // SAFETY: SEE_MASK_NOCLOSEPROCESS gives us ownership of hProcess.
            Ok(Some(unsafe {
                OwnedHandle::from_raw_handle(info.hProcess.0)
            }))
        }
        Ok(()) => Err(Error::Platform(
            "elevated helper has no process handle".into(),
        )),
        Err(err) if err.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
        Err(err) => Err(win_err("ShellExecuteExW(runas)", &err)),
    }
}
