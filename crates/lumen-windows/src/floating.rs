//! The notes window: a normal, resizable GPUI window turned into a tool
//! window (no taskbar button, not in Alt+Tab) that can float above the
//! other windows.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, GetClientRect, GetWindowLongPtrW,
    GetWindowRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTNOWHERE, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, HWND_NOTOPMOST, HWND_TOPMOST, IsZoomed, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
    WM_NCHITTEST, WNDPROC, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_SYSMENU,
};

/// GPUI's window procedure, which the notes window's subclass forwards to.
static GPUI_WNDPROC: AtomicIsize = AtomicIsize::new(0);

/// How far (at 96 dpi) inside the top and bottom edges a press resizes
/// the window instead of reaching the content or dragging it.
const EDGE: i32 = 6;

/// Answers `WM_NCHITTEST` with the top and bottom resize edges where GPUI
/// would answer the content or a drag area: the header and footer of the
/// notes window are drag areas reaching its edges, and the thin frame
/// Windows leaves below the content is hard to hit.
unsafe extern "system" fn notes_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the value was read from GWLP_WNDPROC of a GPUI window before
    // it was replaced, so it is a valid window procedure.
    let previous: WNDPROC = unsafe { std::mem::transmute(GPUI_WNDPROC.load(Ordering::Acquire)) };
    // SAFETY: forwards the message to the original procedure.
    let result = unsafe { CallWindowProcW(previous, hwnd, msg, wparam, lparam) };
    if msg != WM_NCHITTEST {
        return result;
    }
    #[allow(clippy::cast_possible_wrap, reason = "hit-test codes are small")]
    let replaceable = [HTCLIENT, HTCAPTION, HTNOWHERE].map(|h| h as isize);
    if !replaceable.contains(&result.0) {
        return result;
    }
    edge_at(hwnd, lparam).map_or(result, |hit| LRESULT(hit.cast_signed() as isize))
}

/// The low 16 bits of `value`, as a signed coordinate.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "packed words"
)]
fn signed_word(value: isize) -> i32 {
    i32::from((value as u16).cast_signed())
}

/// The resize edge under the cursor (`lparam` of `WM_NCHITTEST`), if any.
fn edge_at(hwnd: HWND, lparam: LPARAM) -> Option<u32> {
    // SAFETY: plain queries on a live window, into locals.
    unsafe {
        if IsZoomed(hwnd).as_bool() {
            return None;
        }
        let mut point = POINT {
            x: signed_word(lparam.0),
            y: signed_word(lparam.0 >> 16),
        };
        if !ScreenToClient(hwnd, &raw mut point).as_bool() {
            return None;
        }
        let mut client = RECT::default();
        GetClientRect(hwnd, &raw mut client).ok()?;
        #[allow(clippy::cast_possible_wrap, reason = "dpi is small")]
        let edge = EDGE * GetDpiForWindow(hwnd).max(96) as i32 / 96;
        let corner = 2 * edge;
        let side = |top, left, right| {
            if point.x < client.left + corner {
                left
            } else if point.x >= client.right - corner {
                right
            } else {
                top
            }
        };
        if point.y < client.top + edge {
            Some(side(HTTOP, HTTOPLEFT, HTTOPRIGHT))
        } else if point.y >= client.bottom - edge {
            Some(side(HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT))
        } else {
            None
        }
    }
}

/// Lets the user resize `hwnd` from its top and bottom edges.
fn subclass(hwnd: HWND) {
    let ours = (notes_wndproc as *const () as usize).cast_signed();
    // SAFETY: `hwnd` is a live window of this thread; only its procedure
    // changes, to one that forwards every message to the old one.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if current == 0 || current == ours {
            return;
        }
        GPUI_WNDPROC.store(current, Ordering::Release);
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ours);
    }
}

/// Makes `hwnd` a tool window, above the others when `on_top`. Call it
/// before the window is first shown: the taskbar only notices the style
/// of a window when it appears.
///
/// The window menu and the minimise/maximise boxes go too: GPUI draws
/// over the title bar, but DWM still paints the caption buttons (a faint
/// close button, for a tool window) in the top-right corner while they
/// are in the style. The resizable frame stays, and the top and bottom
/// edges resize the window even over the header and footer.
pub fn make_floating(hwnd: isize, on_top: bool) {
    let hwnd = HWND(hwnd as *mut _);
    // SAFETY: `hwnd` is a live window of this thread; plain style changes.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        #[allow(clippy::cast_possible_wrap, reason = "small style bits")]
        let style = (style & !(WS_EX_APPWINDOW.0 as isize)) | WS_EX_TOOLWINDOW.0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        #[allow(clippy::cast_possible_wrap, reason = "small style bits")]
        let caption = (WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !caption);
    }
    subclass(hwnd);
    set_always_on_top(hwnd.0 as isize, on_top);
}

/// Puts `hwnd` above the other windows (or back among them).
pub fn set_always_on_top(hwnd: isize, on_top: bool) {
    let hwnd = HWND(hwnd as *mut _);
    let after = if on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: `hwnd` is a live window; only its z-order and frame change.
    if let Err(err) = unsafe {
        SetWindowPos(
            hwnd,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
    } {
        log::warn!("cannot change the notes window's z-order: {err}");
    }
}

/// Moves `hwnd`'s top-left corner to `(x, y)` (physical pixels), then
/// back inside `work` if it sticks out: moving to a monitor with another
/// scale resizes the window.
pub fn move_window_into(hwnd: isize, x: i32, y: i32, work: lumen_core::window_position::PixelRect) {
    let hwnd = HWND(hwnd as *mut _);
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: `hwnd` is a live window; only its position changes.
    if let Err(err) = unsafe { SetWindowPos(hwnd, None, x, y, 0, 0, flags) } {
        log::warn!("cannot move the notes window: {err}");
        return;
    }
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out-pointer.
    if unsafe { GetWindowRect(hwnd, &raw mut rect) }.is_err() {
        return;
    }
    let inside = |start: i32, length: i32, min: i32, max: i32| {
        start.min(max.saturating_sub(length)).max(min)
    };
    let left = inside(rect.left, rect.right - rect.left, work.left, work.right);
    let top = inside(rect.top, rect.bottom - rect.top, work.top, work.bottom);
    if (left, top) != (rect.left, rect.top) {
        // SAFETY: as above.
        let _ = unsafe { SetWindowPos(hwnd, None, left, top, 0, 0, flags) };
    }
}
