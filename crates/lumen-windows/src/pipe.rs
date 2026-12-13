//! Named pipe used to stream the index from the elevated helper.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use lumen_core::{Error, Result};
use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::core::HSTRING;

use crate::com::win_err;

pub(crate) const PREFIX: &str = r"\\.\pipe\lumen-index-";

/// Creates the (single, local-only, read side) instance of the pipe.
/// `FILE_FLAG_FIRST_PIPE_INSTANCE` fails if another process squatted the name.
pub(crate) fn create_server(name: &str) -> Result<OwnedHandle> {
    let name_w = HSTRING::from(name);
    // SAFETY: `name_w` outlives the call; default security (creator and
    // administrators get access, which is what the elevated helper needs).
    let handle = unsafe {
        CreateNamedPipeW(
            &name_w,
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            1 << 20,
            0,
            None,
        )
    };
    if handle.is_invalid() {
        return Err(win_err(
            "CreateNamedPipeW",
            &windows::core::Error::from_thread(),
        ));
    }
    // SAFETY: the handle is valid and now owned by us.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

/// Blocks until a client connects.
pub(crate) fn accept(pipe: &OwnedHandle) -> Result<()> {
    // SAFETY: `pipe` is a live pipe handle; synchronous call.
    match unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) } {
        Ok(()) => Ok(()),
        Err(err) if err.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
        Err(err) => Err(Error::Platform(format!("ConnectNamedPipe: {err}"))),
    }
}
