//! The text selected in the program in front, for a new note: read with
//! UI Automation (`TextPattern`), which leaves the clipboard alone, and
//! only where that is not available with a copy (<kbd>Ctrl</kbd>+<kbd>C</kbd>)
//! after which the clipboard's old content is put back.
//!
//! Nothing is read from programs running as administrator (Windows keeps
//! a program that is not from reading or typing into them), and no copy
//! is typed into terminals, editors with a terminal, remote desktops and
//! virtual machines, where <kbd>Ctrl</kbd>+<kbd>C</kbd> means something else.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
};

use crate::clipboard::{self, SavedClipboard};
use crate::com::ComGuard;

/// How many parents of the focused element may hold the text (a page's
/// document around the link that has the focus).
const MAX_ANCESTORS: usize = 8;
/// Longest wait for a program to answer UI Automation.
const UIA_TIMEOUT_MS: u32 = 600;
/// Longest wait for the shortcut's keys to be released before copying.
const RELEASE_TIMEOUT: Duration = Duration::from_millis(1500);
/// Longest wait for the program to copy.
const COPY_TIMEOUT: Duration = Duration::from_millis(500);
/// Most characters read through UI Automation.
const MAX_CHARS: i32 = 200_000;

/// Window classes of terminals: <kbd>Ctrl</kbd>+<kbd>C</kbd> stops the
/// running command there.
const NO_COPY_CLASSES: &[&str] = &[
    "ConsoleWindowClass",
    "CASCADIA_HOSTING_WINDOW_CLASS",
    "PseudoConsoleWindow",
    "VirtualConsoleClass",
    "mintty",
    "PuTTY",
    "KiTTY",
];

/// Programs (executable names, lower case, without `.exe`) where
/// <kbd>Ctrl</kbd>+<kbd>C</kbd> may stop a command or go to another
/// computer.
const NO_COPY_APPS: &[&str] = &[
    "windowsterminal",
    "openconsole",
    "conhost",
    "cmd",
    "powershell",
    "powershell_ise",
    "pwsh",
    "wsl",
    "wezterm-gui",
    "alacritty",
    "mintty",
    "putty",
    "kitty",
    "tabby",
    "hyper",
    "conemu",
    "conemu64",
    "warp",
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "idea64",
    "pycharm64",
    "webstorm64",
    "rider64",
    "clion64",
    "goland64",
    "phpstorm64",
    "rustrover64",
    "datagrip64",
    "studio64",
    "mstsc",
    "msrdc",
    "vmconnect",
    "vmware",
    "vmware-vmx",
    "virtualboxvm",
];

/// Where the mouse pointer is, in physical pixels of the virtual screen.
pub fn pointer_position() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    // SAFETY: `point` is a valid out-pointer.
    unsafe { GetCursorPos(&raw mut point) }.ok()?;
    Some((point.x, point.y))
}

/// The text selected in the window in front, if any. Blocks for up to
/// about two seconds (a program slow to answer, the shortcut's keys still
/// held): call it off the UI thread, before a window of Lumen comes to the
/// front.
pub fn selected_text() -> Option<String> {
    // SAFETY: plain FFI call.
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out-pointer.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut pid)) };
    // SAFETY: plain FFI call.
    if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
        return None;
    }
    if !crate::is_elevated() && clipboard::runs_elevated(pid) {
        log::debug!("selected text: the window in front runs as administrator");
        return None;
    }
    match automation_selection() {
        Reading::Text(text) => return Some(text),
        Reading::Nothing => return None,
        Reading::Unknown => {}
    }
    if !copy_allowed(window, pid) {
        log::debug!("selected text: no copy typed into this program");
        return None;
    }
    copy_selection(window)
}

/// What UI Automation says about the selection.
enum Reading {
    Text(String),
    /// The focused element has text and nothing of it is selected.
    Nothing,
    /// No element with text, or the program did not answer.
    Unknown,
}

fn automation_selection() -> Reading {
    let Ok(_com) = ComGuard::multithreaded() else {
        return Reading::Unknown;
    };
    // SAFETY: COM is initialised on this thread; the object is released
    // when dropped.
    let automation: IUIAutomation =
        match unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) } {
            Ok(automation) => automation,
            Err(err) => {
                log::debug!("UI Automation unavailable: {err}");
                return Reading::Unknown;
            }
        };
    if let Ok(automation) = windows::core::Interface::cast::<IUIAutomation2>(&automation) {
        // SAFETY: plain COM calls on a live object.
        unsafe {
            let _ = automation.SetConnectionTimeout(UIA_TIMEOUT_MS);
            let _ = automation.SetTransactionTimeout(UIA_TIMEOUT_MS);
        }
    }
    // SAFETY: plain COM calls on live objects.
    let Ok(element) = (unsafe { automation.GetFocusedElement() }) else {
        return Reading::Unknown;
    };
    // SAFETY: as above.
    let Ok(walker) = (unsafe { automation.ControlViewWalker() }) else {
        return Reading::Unknown;
    };
    let mut element: Option<IUIAutomationElement> = Some(element);
    for _ in 0..=MAX_ANCESTORS {
        let Some(current) = element.take() else {
            break;
        };
        // SAFETY: as above; an element without the pattern is an error.
        let pattern =
            unsafe { current.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) };
        if let Ok(pattern) = pattern {
            return read_selection(&pattern);
        }
        // SAFETY: as above; the root has no parent (an error).
        element = unsafe { walker.GetParentElement(&current) }.ok();
    }
    Reading::Unknown
}

fn read_selection(pattern: &IUIAutomationTextPattern) -> Reading {
    // SAFETY: plain COM calls on live objects.
    let Ok(ranges) = (unsafe { pattern.GetSelection() }) else {
        return Reading::Unknown;
    };
    // SAFETY: as above.
    let count = unsafe { ranges.Length() }.unwrap_or(0);
    let mut parts = Vec::new();
    for index in 0..count {
        // SAFETY: as above, with an index below the length.
        let Ok(range) = (unsafe { ranges.GetElement(index) }) else {
            continue;
        };
        // SAFETY: as above.
        if let Ok(text) = unsafe { range.GetText(MAX_CHARS) } {
            parts.push(text.to_string());
        }
    }
    let text = parts.join("\n");
    if text.trim().is_empty() {
        Reading::Nothing
    } else {
        Reading::Text(text)
    }
}

/// Whether <kbd>Ctrl</kbd>+<kbd>C</kbd> only copies in `window` of
/// process `pid`.
fn copy_allowed(window: HWND, pid: u32) -> bool {
    let mut class = [0u16; 128];
    // SAFETY: the buffer's length is passed with it.
    let len = unsafe { GetClassNameW(window, &mut class) };
    let class = String::from_utf16_lossy(&class[..usize::try_from(len).unwrap_or(0)]);
    if NO_COPY_CLASSES.contains(&class.as_str()) {
        return false;
    }
    let Some(path) = clipboard::process_path(pid) else {
        return false;
    };
    let stem = std::path::Path::new(&path)
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().to_lowercase());
    !NO_COPY_APPS.contains(&stem.as_str())
}

/// Copies the selection of `window` and puts the clipboard back as it
/// was. The copy and the restore are left out of Lumen's clipboard history.
fn copy_selection(window: HWND) -> Option<String> {
    // The shortcut's Alt would turn the copy into Ctrl+Alt+C.
    if !clipboard::wait_for_released_keys(RELEASE_TIMEOUT) {
        return None;
    }
    // SAFETY: plain FFI call.
    if unsafe { GetForegroundWindow() } != window {
        return None;
    }
    let saved = SavedClipboard::take()?;
    let before = clipboard::sequence_number();
    clipboard::begin_quiet(before);
    clipboard::send_ctrl_c();
    let start = Instant::now();
    while clipboard::sequence_number() == before {
        if start.elapsed() > COPY_TIMEOUT {
            // Nothing selected: nothing was copied, nothing to put back.
            clipboard::end_quiet(clipboard::sequence_number());
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Lets the program finish writing every format.
    std::thread::sleep(Duration::from_millis(30));
    let text = clipboard::open_clipboard(HWND::default()).and_then(|_open| clipboard::read_text());
    if let Err(err) = saved.restore() {
        log::warn!("cannot put the clipboard back after copying the selection: {err}");
    }
    clipboard::end_quiet(clipboard::sequence_number());
    text
}
