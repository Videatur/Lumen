//! Ensures only one launcher runs per user session.

use lumen_core::Result;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::HSTRING;

use crate::com::win_err;

/// Holds a named mutex for the lifetime of the process.
#[derive(Debug)]
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    /// `Ok(None)` if another instance already holds the mutex.
    pub fn acquire(name: &str) -> Result<Option<Self>> {
        let name = HSTRING::from(format!(r"Local\{name}"));
        // SAFETY: `name` outlives the call; default security attributes.
        let handle =
            unsafe { CreateMutexW(None, false, &name) }.map_err(|e| win_err("CreateMutexW", &e))?;
        // SAFETY: read immediately after the call that set it.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: `handle` was just returned by CreateMutexW.
            let _ = unsafe { CloseHandle(handle) };
            return Ok(None);
        }
        Ok(Some(Self(handle)))
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: we own the handle.
        let _ = unsafe { CloseHandle(self.0) };
    }
}
