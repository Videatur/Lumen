//! Starting `Lumen` when the user signs in: a value in
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, which needs no
//! administrator rights. The launcher starts non-elevated, as it must.
//! Only the installed copy (`%ProgramFiles%\Lumen`) registers itself.
//!
//! Task Manager's "Startup apps" can switch the entry off without removing
//! it (`…\Explorer\StartupApproved\Run`). That choice is kept when the
//! entry is refreshed at startup; only turning the option on in Lumen's
//! settings clears it.

use lumen_core::{Error, Result};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{PCWSTR, w};

/// Passed on the command line by the `Run` entry: start without a window.
pub const AUTOSTART_ARG: &str = "--autostart";

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED_KEY: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const VALUE: PCWSTR = w!("Lumen");

fn check(call: &str, status: WIN32_ERROR) -> Result<()> {
    if status.is_ok() {
        Ok(())
    } else {
        Err(Error::Platform(format!(
            "{call}: {}",
            windows::core::Error::from(status.to_hresult())
        )))
    }
}

/// The command the `Run` entry should hold: the installed executable.
fn command() -> Result<String> {
    let exe = crate::install::installed_exe()
        .ok_or_else(|| Error::Platform("%ProgramFiles% is not set".into()))?;
    Ok(format!("\"{}\" {AUTOSTART_ARG}", exe.display()))
}

/// The command currently registered, if any.
fn registered() -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = u32::try_from(size_of_val(&buffer)).unwrap_or(0);
    // SAFETY: the buffer and its size in bytes are valid for the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            VALUE,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..len]))
}

/// Registers or removes the `Run` entry. `explicit`: the user just turned
/// the option on, so a "disabled" mark left by Task Manager is cleared too.
pub fn set_launch_at_startup(enabled: bool, explicit: bool) -> Result<()> {
    if !enabled {
        // SAFETY: plain FFI call with static strings.
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, VALUE) };
        if status != ERROR_FILE_NOT_FOUND {
            check("RegDeleteKeyValueW", status)?;
            log::info!("launch at startup: off");
        }
        return Ok(());
    }
    if !crate::install::is_installed_copy() {
        // A development or portable copy never registers itself.
        return Ok(());
    }
    let command = command()?;
    if registered().as_deref() != Some(command.as_str()) {
        let data: Vec<u16> = command.encode_utf16().chain([0]).collect();
        // SAFETY: `data` is a null-terminated UTF-16 string of the size given.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                VALUE,
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                u32::try_from(data.len() * 2).unwrap_or(0),
            )
        };
        check("RegSetKeyValueW", status)?;
        log::info!("launch at startup: {command}");
    }
    if explicit {
        // SAFETY: plain FFI call with static strings; absent is fine.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED_KEY, VALUE) };
    }
    Ok(())
}
