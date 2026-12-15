//! COM plumbing shared by the shell-based modules.

use std::marker::PhantomData;

use lumen_core::Error;
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{IEnumShellItems, IShellItem, SIGDN};
use windows::core::PWSTR;

/// Converts a windows-rs error, keeping the HRESULT message.
pub(crate) fn win_err(context: &str, err: &windows::core::Error) -> Error {
    Error::Platform(format!("{context}: {err}"))
}

/// Initialises COM (single-threaded apartment, as the shell requires) for
/// the current thread and uninitialises it on drop. Not `Send`: COM
/// initialisation is per thread.
pub(crate) struct ComGuard {
    owns_init: bool,
    _not_send: PhantomData<*const ()>,
}

impl ComGuard {
    pub(crate) fn apartment() -> Result<Self, Error> {
        Self::init(COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
    }

    /// The multithreaded apartment, as UI Automation clients should use.
    pub(crate) fn multithreaded() -> Result<Self, Error> {
        Self::init(COINIT_MULTITHREADED)
    }

    fn init(mode: COINIT) -> Result<Self, Error> {
        // SAFETY: plain FFI call with no pointers; balanced by `Drop`.
        let hr = unsafe { CoInitializeEx(None, mode) };
        if hr == RPC_E_CHANGED_MODE {
            // The thread already joined another apartment (e.g. an MTA
            // worker). COM is usable; we must just not uninitialise it.
            return Ok(Self {
                owns_init: false,
                _not_send: PhantomData,
            });
        }
        hr.ok().map_err(|e| win_err("CoInitializeEx", &e))?;
        Ok(Self {
            owns_init: true,
            _not_send: PhantomData,
        })
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.owns_init {
            // SAFETY: balances the successful `CoInitializeEx` in `apartment`.
            unsafe { CoUninitialize() };
        }
    }
}

/// Takes ownership of a string allocated with `CoTaskMemAlloc`.
///
/// # Safety
/// `ptr` must be null or a valid NUL-terminated UTF-16 string allocated by
/// `CoTaskMemAlloc`, not used again by the caller.
pub(crate) unsafe fn take_co_string(ptr: PWSTR) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: guaranteed by the caller.
    let text = unsafe { ptr.to_string() }.ok();
    // SAFETY: the caller transferred ownership of the allocation to us.
    unsafe { CoTaskMemFree(Some(ptr.0.cast_const().cast())) };
    text
}

/// `IShellItem::GetDisplayName` as an owned `String`.
pub(crate) fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: `item` is a live COM interface; the returned string is ours.
    let ptr = unsafe { item.GetDisplayName(kind) }.ok()?;
    // SAFETY: `GetDisplayName` allocates the string with `CoTaskMemAlloc`.
    unsafe { take_co_string(ptr) }
}

/// Iterator over an `IEnumShellItems`, stopping at the end or on error.
pub(crate) struct ShellItems(pub(crate) IEnumShellItems);

impl Iterator for ShellItems {
    type Item = IShellItem;

    fn next(&mut self) -> Option<IShellItem> {
        let mut slot = [None];
        let mut fetched = 0u32;
        // SAFETY: `slot` has room for exactly the one element requested and
        // `fetched` outlives the call.
        unsafe { self.0.Next(&mut slot, Some(&raw mut fetched)) }.ok()?;
        if fetched == 0 {
            return None;
        }
        slot[0].take()
    }
}
