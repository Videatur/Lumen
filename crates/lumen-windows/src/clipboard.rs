//! The clipboard history's Windows side: watching the clipboard
//! (`AddClipboardFormatListener`) for text, pictures (`PNG`, `CF_DIBV5`,
//! `CF_DIB`) and files (`CF_HDROP`), encrypting the history (DPAPI),
//! putting pictures and files back on the clipboard and pasting an entry
//! into the window that was active (`SendInput`).
//!
//! Copies that ask not to be kept are left out, as Windows' own history
//! (Win+V) does: those with the `ExcludeClipboardContentFromMonitorProcessing`
//! or `Clipboard Viewer Ignore` format, or `CanIncludeInClipboardHistory`
//! set to 0 (password managers set them on the passwords they copy).

use std::cell::RefCell;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use lumen_core::clipboard::{Captured, Content, MAX_IMAGE_BYTES, MAX_TEXT_BYTES, image};
use lumen_core::platform::DataProtector;
use lumen_core::{Error, Result};
use windows::Win32::Foundation::{
    GlobalFree, HANDLE, HGLOBAL, HLOCAL, HWND, LPARAM, LRESULT, LocalFree, WPARAM,
};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardOwner, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow,
    GetMessageW, GetWindowThreadProcessId, HWND_MESSAGE, IsWindow, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, WINDOW_EX_STYLE, WM_CLIPBOARDUPDATE,
    WM_CLOSE, WM_DESTROY, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{PWSTR, w};

/// `CF_UNICODETEXT`.
const CF_UNICODETEXT: u32 = 13;
/// `CF_DIB`: a bitmap.
const CF_DIB: u32 = 8;
/// `CF_DIBV5`: a bitmap with a version 5 header (and transparency).
const CF_DIBV5: u32 = 17;
/// `CF_HDROP`: files copied in Explorer.
const CF_HDROP: u32 = 15;
/// More files copied at once are not all recorded.
const MAX_FILES: u32 = 1000;
/// How long to wait for another program to close the clipboard.
const OPEN_ATTEMPTS: u32 = 10;
const OPEN_RETRY: Duration = Duration::from_millis(15);

type OnCopy = Box<dyn Fn(Captured)>;

thread_local! {
    /// The watcher thread's callback, reached from its window procedure.
    static ON_COPY: RefCell<Option<OnCopy>> = const { RefCell::new(None) };
    /// The clipboard's sequence number when last read: each change once.
    static LAST_SEQUENCE: RefCell<u32> = const { RefCell::new(0) };
}

/// Watches the clipboard on a thread of its own; stops when dropped.
pub struct ClipboardMonitor {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for ClipboardMonitor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipboardMonitor").finish_non_exhaustive()
    }
}

impl ClipboardMonitor {
    /// Calls `on_copy`, on the watcher thread, with every text copied
    /// from now on that may be kept.
    pub fn spawn(on_copy: impl Fn(Captured) + Send + 'static) -> Result<Self> {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<isize>>();
        let thread = std::thread::Builder::new()
            .name("clipboard-monitor".into())
            .spawn(move || {
                let hwnd = match create_window() {
                    Ok(hwnd) => hwnd,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                ON_COPY.with(|cell| *cell.borrow_mut() = Some(Box::new(on_copy)));
                // SAFETY: plain FFI call; the sequence number needs no lock.
                LAST_SEQUENCE.with(|s| *s.borrow_mut() = unsafe { GetClipboardSequenceNumber() });
                // SAFETY: `hwnd` is the window just created on this thread.
                if let Err(err) = unsafe { AddClipboardFormatListener(hwnd) } {
                    // SAFETY: as above.
                    let _ = unsafe { DestroyWindow(hwnd) };
                    let _ = ready_tx.send(Err(Error::Platform(format!(
                        "AddClipboardFormatListener: {err}"
                    ))));
                    return;
                }
                let _ = ready_tx.send(Ok(hwnd.0 as isize));
                log::info!("watching the clipboard");
                let mut msg = MSG::default();
                // SAFETY: `msg` is a valid out-pointer; 0 means WM_QUIT, -1 an error.
                while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0 > 0 {
                    // SAFETY: a message just read from this thread's queue.
                    unsafe { DispatchMessageW(&raw const msg) };
                }
                ON_COPY.with(|cell| cell.borrow_mut().take());
            })
            .map_err(|e| Error::Platform(format!("cannot spawn the clipboard thread: {e}")))?;
        let hwnd = ready_rx
            .recv()
            .map_err(|_| Error::Platform("clipboard thread exited early".into()))??;
        Ok(Self {
            hwnd,
            thread: Some(thread),
        })
    }
}

impl Drop for ClipboardMonitor {
    fn drop(&mut self) {
        // WM_CLOSE destroys the window, which ends the thread's loop.
        // SAFETY: the window belongs to the watcher thread, alive until joined.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut _)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A message-only window: it receives `WM_CLIPBOARDUPDATE` and nothing else.
fn create_window() -> Result<HWND> {
    let class = w!("Lumen.ClipboardMonitor");
    // SAFETY: plain FFI calls; `class` is a static string, the window
    // procedure lives for the whole program.
    unsafe {
        let instance = GetModuleHandleW(None)
            .map_err(|e| Error::Platform(format!("GetModuleHandleW: {e}")))?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Fails harmlessly if the class exists (the watcher restarted).
        RegisterClassW(&raw const wc);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Lumen clipboard"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| Error::Platform(format!("cannot create the clipboard window: {e}")))
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            on_clipboard_update(hwnd);
            LRESULT(0)
        }
        WM_CLOSE => {
            // SAFETY: our own window, on its own thread.
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: plain FFI calls on the window's own thread.
            unsafe {
                let _ = RemoveClipboardFormatListener(hwnd);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        // SAFETY: the default processing of every other message.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn on_clipboard_update(hwnd: HWND) {
    // SAFETY: plain FFI call.
    let sequence = unsafe { GetClipboardSequenceNumber() };
    let seen = LAST_SEQUENCE.with(|s| std::mem::replace(&mut *s.borrow_mut(), sequence));
    if sequence == seen {
        return;
    }
    let Some(captured) = read_clipboard(hwnd) else {
        return;
    };
    ON_COPY.with(|cell| {
        if let Some(on_copy) = cell.borrow().as_ref() {
            on_copy(captured);
        }
    });
}

/// Closes the clipboard when dropped.
struct OpenedClipboard;

impl Drop for OpenedClipboard {
    fn drop(&mut self) {
        // SAFETY: only built after OpenClipboard succeeded on this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

fn open_clipboard(hwnd: HWND) -> Option<OpenedClipboard> {
    for _ in 0..OPEN_ATTEMPTS {
        // SAFETY: plain FFI call with our own window.
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            return Some(OpenedClipboard);
        }
        // Another program holds it for a moment.
        std::thread::sleep(OPEN_RETRY);
    }
    log::debug!("clipboard busy: copy not recorded");
    None
}

/// Formats of the clipboard, by number or registered name.
struct Formats {
    /// Marks of copies not to keep.
    excluded: [u32; 2],
    /// `CanIncludeInClipboardHistory`: a DWORD, 0 = do not keep.
    history_flag: u32,
    /// `PNG`, which browsers and Office copy besides the bitmap.
    png: u32,
}

impl Formats {
    fn get() -> Self {
        let format = |name: windows::core::PCWSTR| {
            // SAFETY: a static, NUL-terminated name.
            unsafe { RegisterClipboardFormatW(name) }
        };
        Self {
            excluded: [
                format(w!("ExcludeClipboardContentFromMonitorProcessing")),
                format(w!("Clipboard Viewer Ignore")),
            ],
            history_flag: format(w!("CanIncludeInClipboardHistory")),
            png: format(w!("PNG")),
        }
    }
}

/// Whether the clipboard holds `format` (no need to open it).
fn has(format: u32) -> bool {
    // SAFETY: plain FFI call.
    format != 0 && unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// Whether the clipboard holds something the history keeps and nothing
/// marked as not to be kept.
fn worth_reading(formats: &Formats) -> bool {
    !formats.excluded.into_iter().any(has)
        && [CF_HDROP, CF_UNICODETEXT, formats.png, CF_DIBV5, CF_DIB]
            .into_iter()
            .any(has)
}

/// What is on the clipboard and who put it there, unless it is marked as
/// not to be kept. Copied files come first, then text, then a picture
/// (a spreadsheet's cells are copied as text and as a picture of them).
fn read_clipboard(hwnd: HWND) -> Option<Captured> {
    let formats = Formats::get();
    // A first look, without blocking the clipboard for nothing.
    if !worth_reading(&formats) {
        return None;
    }
    let app = clipboard_owner();
    let _open = open_clipboard(hwnd)?;
    // Again while it is open: the content may have changed in between (a
    // password manager's copy), and now it cannot change until it is read.
    if !worth_reading(&formats) {
        return None;
    }
    if has(formats.history_flag) && read_dword(formats.history_flag) == Some(0) {
        return None;
    }
    let content = if has(CF_HDROP) {
        Content::Files(read_files()?)
    } else if has(CF_UNICODETEXT) {
        Content::Text(read_text()?)
    } else {
        read_image(&formats)?
    };
    Some(Captured {
        content,
        own: app.as_ref().is_some_and(|(pid, _)| {
            // SAFETY: plain FFI call.
            *pid == unsafe { GetCurrentProcessId() }
        }),
        app: app.and_then(|(_, path)| path),
    })
}

/// The paths of the files copied in Explorer. The clipboard must be open.
fn read_files() -> Option<Vec<String>> {
    // SAFETY: the clipboard is open; the handle stays owned by it.
    let handle = unsafe { GetClipboardData(CF_HDROP) }.ok()?;
    let drop = HDROP(handle.0);
    // SAFETY: 0xFFFFFFFF asks for the number of files.
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    let mut files = Vec::new();
    for index in 0..count.min(MAX_FILES) {
        // SAFETY: no buffer: the length of the path, without its NUL.
        let len = unsafe { DragQueryFileW(drop, index, None) } as usize;
        let mut buffer = vec![0u16; len + 1];
        // SAFETY: the buffer holds the path and its NUL.
        let copied = unsafe { DragQueryFileW(drop, index, Some(&mut buffer)) } as usize;
        files.push(String::from_utf16_lossy(&buffer[..copied.min(len)]));
    }
    Some(files)
}

/// The picture, as PNG: the `PNG` format as it is, else the bitmap
/// converted. The clipboard must be open.
fn read_image(formats: &Formats) -> Option<Content> {
    let png = if has(formats.png) {
        with_data(formats.png, |data, size| {
            // SAFETY: `size` readable bytes.
            Some(unsafe { std::slice::from_raw_parts(data, size) }.to_vec())
        })
        .filter(|png| image::png_size(png).is_some())
    } else {
        None
    };
    let png = if let Some(png) = png {
        png
    } else {
        let format = if has(CF_DIBV5) { CF_DIBV5 } else { CF_DIB };
        let picture = with_data(format, |data, size| {
            // SAFETY: `size` readable bytes.
            image::dib_to_rgba(unsafe { std::slice::from_raw_parts(data, size) })
        })?;
        image::encode_png(&picture)?
    };
    if png.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let (width, height) = image::png_size(&png)?;
    Some(Content::Image { png, width, height })
}

/// Puts the picture `png` on the clipboard, as a bitmap (which every
/// program pastes) and as PNG (which keeps transparency where accepted).
pub fn write_image(png: &[u8]) -> Result<()> {
    let dib = image::png_to_dib(png).ok_or_else(|| Error::Platform("unreadable picture".into()))?;
    let formats = Formats::get();
    write_formats(&[(CF_DIB, &dib), (formats.png, png)])
}

/// Puts files on the clipboard, as Explorer copies them: pasting them
/// in a folder copies them there.
pub fn write_files(paths: &[&str]) -> Result<()> {
    // DROPFILES: offset of the list, a point, two flags (fWide = 1).
    let mut drop = Vec::new();
    drop.extend_from_slice(&20u32.to_le_bytes());
    drop.extend_from_slice(&[0; 12]);
    drop.extend_from_slice(&1u32.to_le_bytes());
    for path in paths {
        for unit in path.encode_utf16().chain([0]) {
            drop.extend_from_slice(&unit.to_le_bytes());
        }
    }
    drop.extend_from_slice(&[0, 0]);
    let effect = format_named(w!("Preferred DropEffect"));
    // DROPEFFECT_COPY.
    write_formats(&[(CF_HDROP, &drop), (effect, &1u32.to_le_bytes())])
}

fn format_named(name: windows::core::PCWSTR) -> u32 {
    // SAFETY: a static, NUL-terminated name.
    unsafe { RegisterClipboardFormatW(name) }
}

/// Replaces the clipboard's content with `data`, one block per format.
fn write_formats(data: &[(u32, &[u8])]) -> Result<()> {
    let mut opened = None;
    for _ in 0..OPEN_ATTEMPTS {
        // SAFETY: plain FFI call; no owner window is needed to set data.
        if unsafe { OpenClipboard(None) }.is_ok() {
            opened = Some(OpenedClipboard);
            break;
        }
        std::thread::sleep(OPEN_RETRY);
    }
    let _open = opened.ok_or_else(|| Error::Platform("the clipboard is busy".into()))?;
    // SAFETY: the clipboard is open by this thread.
    unsafe { EmptyClipboard() }.map_err(|e| Error::Platform(format!("EmptyClipboard: {e}")))?;
    for &(format, bytes) in data {
        if format == 0 {
            continue;
        }
        // SAFETY: a new movable block, filled and handed to the clipboard,
        // which owns it once SetClipboardData succeeds.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())
                .map_err(|e| Error::Platform(format!("GlobalAlloc: {e}")))?;
            let target = GlobalLock(memory);
            if target.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(Error::Platform("GlobalLock failed".into()));
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(memory);
            if let Err(err) = SetClipboardData(format, Some(HANDLE(memory.0))) {
                let _ = GlobalFree(Some(memory));
                return Err(Error::Platform(format!("SetClipboardData: {err}")));
            }
        }
    }
    Ok(())
}

/// Runs `read` on the locked memory of the clipboard's `format`.
/// The clipboard must be open.
fn with_data<T>(format: u32, read: impl FnOnce(*const u8, usize) -> Option<T>) -> Option<T> {
    // SAFETY: the clipboard is open; the handle stays owned by it.
    let handle = unsafe { GetClipboardData(format) }.ok()?;
    let memory = HGLOBAL(handle.0);
    // SAFETY: a global memory handle from the clipboard; unlocked below.
    let data = unsafe { GlobalLock(memory) };
    if data.is_null() {
        return None;
    }
    // SAFETY: as above.
    let size = unsafe { GlobalSize(memory) };
    let result = read(data.cast::<u8>().cast_const(), size);
    // SAFETY: locked above.
    let _ = unsafe { GlobalUnlock(memory) };
    result
}

fn read_dword(format: u32) -> Option<u32> {
    with_data(format, |data, size| {
        // SAFETY: at least 4 readable bytes, as checked.
        (size >= 4).then(|| unsafe { data.cast::<u32>().read_unaligned() })
    })
}

fn read_text() -> Option<String> {
    with_data(CF_UNICODETEXT, |data, size| {
        let units = size / 2;
        // Larger than the history keeps even if all ASCII.
        if units > MAX_TEXT_BYTES + 1 {
            return None;
        }
        #[allow(
            clippy::cast_ptr_alignment,
            reason = "GlobalLock memory is 8-byte aligned"
        )]
        let start = data.cast::<u16>();
        // SAFETY: `size` bytes are readable; global memory is aligned
        // far beyond the 2 bytes of UTF-16.
        let wide = unsafe { std::slice::from_raw_parts(start, units) };
        let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
        Some(String::from_utf16_lossy(&wide[..end]))
    })
}

/// The process that owns the clipboard, and its executable when readable.
fn clipboard_owner() -> Option<(u32, Option<String>)> {
    // SAFETY: plain FFI calls.
    let owner = unsafe { GetClipboardOwner() }.ok()?;
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out-pointer.
    unsafe { GetWindowThreadProcessId(owner, Some(&raw mut pid)) };
    (pid != 0).then(|| (pid, process_path(pid)))
}

fn open_process(pid: u32) -> Option<OwnedHandle> {
    // SAFETY: plain FFI call; the handle is owned below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    // SAFETY: OpenProcess succeeded, so we own the handle.
    Some(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

fn process_path(pid: u32) -> Option<String> {
    let process = open_process(pid)?;
    let mut buffer = [0u16; 1024];
    let mut len = u32::try_from(buffer.len()).ok()?;
    // SAFETY: the buffer holds `len` characters; `len` gets the length.
    unsafe {
        QueryFullProcessImageNameW(
            HANDLE(process.as_raw_handle()),
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &raw mut len,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&buffer[..len as usize]))
}

/// Whether the process runs as administrator; also true when its token
/// cannot be read, which is the case for those processes.
fn runs_elevated(pid: u32) -> bool {
    let Some(process) = open_process(pid) else {
        return true;
    };
    let mut token = HANDLE::default();
    // SAFETY: a valid process handle and out-pointer.
    if unsafe { OpenProcessToken(HANDLE(process.as_raw_handle()), TOKEN_QUERY, &raw mut token) }
        .is_err()
    {
        return true;
    }
    // SAFETY: OpenProcessToken succeeded, so we own `token`.
    let token = unsafe { OwnedHandle::from_raw_handle(token.0) };
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0u32;
    // SAFETY: the buffer is a TOKEN_ELEVATION of the size passed.
    let ok = unsafe {
        GetTokenInformation(
            HANDLE(token.as_raw_handle()),
            TokenElevation,
            Some((&raw mut elevation).cast()),
            u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or(0),
            &raw mut returned,
        )
    }
    .is_ok();
    !ok || elevation.TokenIsElevated != 0
}

/// The window the user is working in, before the launcher appears.
pub fn foreground_window() -> Option<isize> {
    // SAFETY: plain FFI call.
    let hwnd = unsafe { GetForegroundWindow() };
    (!hwnd.is_invalid()).then_some(hwnd.0 as isize)
}

/// What [`paste_into`] managed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pasted {
    /// <kbd>Ctrl</kbd>+<kbd>V</kbd> was sent to the window.
    Yes,
    /// The window runs as administrator: Windows drops input sent to it
    /// by a program that does not (UIPI). The entry is only copied.
    Elevated,
    /// The window is gone or did not come back to the front.
    NoWindow,
}

/// Brings `window` back to the front and pastes into it, once the keys
/// still held (the launcher's Enter, a modifier) are released. Blocks for
/// up to about a second: call it off the UI thread.
pub fn paste_into(window: isize) -> Pasted {
    let hwnd = HWND(window as *mut _);
    // SAFETY: plain FFI calls; a stale handle is only reported as such.
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return Pasted::NoWindow;
    }
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out-pointer.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    if pid == 0 {
        return Pasted::NoWindow;
    }
    if !crate::is_elevated() && runs_elevated(pid) {
        return Pasted::Elevated;
    }
    wait_for_released_keys(Duration::from_secs(1));
    // SAFETY: plain FFI call; allowed, the user's last input came to Lumen.
    let _ = unsafe { SetForegroundWindow(hwnd) };
    let start = Instant::now();
    // SAFETY: plain FFI call.
    while unsafe { GetForegroundWindow() } != hwnd {
        if start.elapsed() > Duration::from_millis(500) {
            log::warn!("the window to paste into did not come back to the front");
            return Pasted::NoWindow;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Lets the window take the focus back before the keys arrive.
    std::thread::sleep(Duration::from_millis(40));
    send_ctrl_v();
    Pasted::Yes
}

fn wait_for_released_keys(limit: Duration) {
    let held = || {
        [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
            .into_iter()
            // SAFETY: plain FFI call; the high bit means "down".
            .any(|key| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
    };
    let start = Instant::now();
    while held() && start.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn send_ctrl_v() {
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                ..Default::default()
            },
        },
    };
    let inputs = [
        key(VK_CONTROL, false),
        key(VK_V, false),
        key(VK_V, true),
        key(VK_CONTROL, true),
    ];
    // SAFETY: the inputs are fully initialised keyboard events.
    let sent = unsafe { SendInput(&inputs, i32::try_from(size_of::<INPUT>()).unwrap_or(0)) };
    if sent as usize != inputs.len() {
        log::warn!("SendInput sent {sent} of {} keys", inputs.len());
    }
}

/// Encrypts with DPAPI for the signed-in user: only this Windows account
/// (on this PC) can read the data back.
#[derive(Debug, Default, Clone, Copy)]
pub struct DpapiProtector;

impl DpapiProtector {
    fn run(
        data: &[u8],
        call: impl FnOnce(
            *const CRYPT_INTEGER_BLOB,
            *mut CRYPT_INTEGER_BLOB,
        ) -> windows::core::Result<()>,
    ) -> Result<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(data.len())
                .map_err(|_| Error::Platform("data too large to encrypt".into()))?,
            pbData: data.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        call(&raw const input, &raw mut output)
            .map_err(|e| Error::Platform(format!("DPAPI: {e}")))?;
        // SAFETY: DPAPI returned `cbData` bytes at `pbData`, freed below.
        let bytes =
            unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
        // SAFETY: allocated by DPAPI with LocalAlloc.
        unsafe { LocalFree(Some(HLOCAL(output.pbData.cast()))) };
        Ok(bytes)
    }
}

impl DataProtector for DpapiProtector {
    fn protect(&self, data: &[u8]) -> Result<Vec<u8>> {
        Self::run(data, |input, output| {
            // SAFETY: valid blobs; no prompt (UI forbidden).
            unsafe {
                CryptProtectData(
                    input,
                    w!("Lumen"),
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    output,
                )
            }
        })
    }

    fn unprotect(&self, data: &[u8]) -> Result<Vec<u8>> {
        Self::run(data, |input, output| {
            // SAFETY: valid blobs; no prompt (UI forbidden).
            unsafe {
                CryptUnprotectData(
                    input,
                    None,
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    output,
                )
            }
        })
    }
}
