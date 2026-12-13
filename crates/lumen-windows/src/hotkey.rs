//! System-wide shortcut through `RegisterHotKey`.
//!
//! The hotkey is registered on a dedicated thread with its own message loop,
//! so it does not depend on GPUI's window procedure. `WM_HOTKEY` messages
//! are forwarded to a callback; dropping the listener posts `WM_QUIT` and
//! joins the thread, which unregisters the hotkey.

use std::sync::mpsc;
use std::thread::JoinHandle;

use lumen_core::hotkey::{Hotkey, Key};
use lumen_core::{Error, Result};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    UnregisterHotKey, VK_F1, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT, WM_USER,
};

const HOTKEY_ID: i32 = 1;

/// A global shortcut registered on its own message-loop thread; it is
/// unregistered when this is dropped.
pub struct HotkeyListener {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for HotkeyListener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HotkeyListener")
            .field("thread_id", &self.thread_id)
            .finish_non_exhaustive()
    }
}

fn to_win32(hotkey: &Hotkey) -> (HOT_KEY_MODIFIERS, u32) {
    let mut modifiers = MOD_NOREPEAT;
    for (on, flag) in [
        (hotkey.alt, MOD_ALT),
        (hotkey.ctrl, MOD_CONTROL),
        (hotkey.shift, MOD_SHIFT),
        (hotkey.win, MOD_WIN),
    ] {
        if on {
            modifiers |= flag;
        }
    }
    let vk = match hotkey.key {
        Key::Space => u32::from(VK_SPACE.0),
        // Virtual-key codes of A-Z and 0-9 equal their ASCII codes.
        Key::Char(c) => u32::from(c.to_ascii_uppercase()),
        Key::Function(n) => u32::from(VK_F1.0) + u32::from(n) - 1,
    };
    (modifiers, vk)
}

impl HotkeyListener {
    /// Registers `hotkey`; `on_press` runs on the listener thread.
    pub fn spawn(hotkey: &Hotkey, on_press: impl Fn() + Send + 'static) -> Result<Self> {
        let (modifiers, vk) = to_win32(hotkey);
        let display = hotkey.to_string();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32>>();

        let thread = std::thread::Builder::new()
            .name("lumen-hotkey".into())
            .spawn(move || {
                let mut msg = MSG::default();
                // SAFETY: plain FFI calls on this thread; `msg` outlives them.
                // PeekMessageW forces creation of the thread's message queue
                // so that `Drop` can always post WM_QUIT to it.
                let thread_id = unsafe {
                    let _ = PeekMessageW(&raw mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
                    GetCurrentThreadId()
                };
                // SAFETY: no window handle: WM_HOTKEY goes to this thread's queue.
                if let Err(err) = unsafe { RegisterHotKey(None, HOTKEY_ID, modifiers, vk) } {
                    let _ = ready_tx.send(Err(Error::Platform(format!(
                        "cannot register {display} (already used by another program?): {err}"
                    ))));
                    return;
                }
                let _ = ready_tx.send(Ok(thread_id));
                log::info!("global hotkey {display} registered");

                // SAFETY: `msg` is a valid out-pointer; 0 means WM_QUIT, -1 an error.
                while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0 > 0 {
                    if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
                        on_press();
                    }
                }
                // SAFETY: unregisters the hotkey registered above on this thread.
                let _ = unsafe { UnregisterHotKey(None, HOTKEY_ID) };
            })
            .map_err(|e| Error::Platform(format!("cannot spawn hotkey thread: {e}")))?;

        let thread_id = ready_rx
            .recv()
            .map_err(|_| Error::Platform("hotkey thread exited early".into()))??;
        Ok(Self {
            thread_id,
            thread: Some(thread),
        })
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        // SAFETY: the target thread created its queue before reporting ready.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
