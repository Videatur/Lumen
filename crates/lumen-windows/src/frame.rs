//! Removes the thin frame Windows leaves around the launcher window.
//!
//! GPUI creates pop-ups as overlapped windows (`WS_OVERLAPPED` implies a
//! caption and a one-pixel border) and, in `WM_NCCALCSIZE`, only takes the
//! title bar back into the client area. The 1 px border on the left, right
//! and bottom stays non-client: nothing is painted there, so it shows the
//! blurred desktop behind the window as a light outline whose colour follows
//! the background. Subclassing the window to answer `WM_NCCALCSIZE` with
//! "client = whole window" removes it. A window without a non-client area
//! loses the rounded corners and the drop shadow Windows 11 gives captioned
//! windows, so both are asked back from DWM explicitly.
//!
//! The same subclass reports where the user dragged the window (the drag
//! itself is Windows' own move loop, started by GPUI answering `HTCAPTION`
//! for the drag areas), and keeps a double click on a drag area from
//! maximizing the window.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, GWLP_WNDPROC, GetClientRect, GetWindowLongPtrW, GetWindowRect, HTCAPTION,
    SPI_SETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SendMessageW, SetWindowLongPtrW, SetWindowPos, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE,
    WM_NCCALCSIZE, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_SETTINGCHANGE, WNDPROC,
};

/// GPUI's window procedure, called for every message but `WM_NCCALCSIZE`.
/// All GPUI windows share one class, so one value serves every launcher.
static GPUI_WNDPROC: AtomicIsize = AtomicIsize::new(0);

/// Called with the window's new top-left corner (physical pixels) when the
/// user has dragged it somewhere else.
static ON_MOVED: OnceLock<fn(i32, i32)> = OnceLock::new();

/// Top-left corner of the window when the current drag started.
static MOVE_START: (AtomicI32, AtomicI32) = (AtomicI32::new(0), AtomicI32::new(0));

/// Sets the function told where the user dragged the launcher window (its
/// top-left corner, in physical pixels), once the drag ends. Only the first
/// call counts.
pub fn on_window_moved(callback: fn(i32, i32)) {
    let _ = ON_MOVED.set(callback);
}

unsafe extern "system" fn frameless_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the value was read from GWLP_WNDPROC of this very window class
    // before it was replaced, so it is a valid window procedure.
    let previous: WNDPROC = unsafe { std::mem::transmute(GPUI_WNDPROC.load(Ordering::Acquire)) };
    // SAFETY: forwards a message to the original procedure.
    let forward = |msg| unsafe { CallWindowProcW(previous, hwnd, msg, wparam, lparam) };
    match msg {
        WM_NCCALCSIZE if wparam.0 != 0 => {
            // Leaving the proposed rectangle untouched makes the client area
            // cover the whole window: no non-client border at all.
            LRESULT(0)
        }
        // A double click on a drag area would maximize the window: treat the
        // second press as a new press, which starts another drag.
        WM_NCLBUTTONDBLCLK if wparam.0 == HTCAPTION as usize => forward(WM_NCLBUTTONDOWN),
        WM_ENTERSIZEMOVE => {
            if let Some((x, y)) = top_left(hwnd) {
                MOVE_START.0.store(x, Ordering::Relaxed);
                MOVE_START.1.store(y, Ordering::Relaxed);
            }
            forward(msg)
        }
        WM_EXITSIZEMOVE => {
            let result = forward(msg);
            let start = (
                MOVE_START.0.load(Ordering::Relaxed),
                MOVE_START.1.load(Ordering::Relaxed),
            );
            // A click on a drag area without moving enters the loop too.
            if let Some(end) = top_left(hwnd)
                && end != start
                && let Some(callback) = ON_MOVED.get()
            {
                callback(end.0, end.1);
            }
            result
        }
        _ => forward(msg),
    }
}

/// Top-left corner of `hwnd` in physical screen pixels.
fn top_left(hwnd: HWND) -> Option<(i32, i32)> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a local that outlives the call.
    unsafe { GetWindowRect(hwnd, &raw mut rect) }.ok()?;
    Some((rect.left, rect.top))
}

/// Makes the client area of `hwnd` (a raw `HWND`) cover the whole window,
/// keeping the content as large as it was, and where it was or, if given,
/// with its top-left corner at `origin` (physical pixels): GPUI places a
/// pop-up a few pixels off the position it was asked for, which would make
/// a remembered position creep.
///
/// Call it once the window is shown, outside any GPUI update: the resize it
/// causes is reported to GPUI synchronously.
pub fn remove_window_frame(hwnd: isize, origin: Option<(i32, i32)>) {
    let hwnd = HWND(hwnd as *mut _);
    let ours = (frameless_wndproc as *const () as usize).cast_signed();
    // SAFETY: `hwnd` is a live window of this thread; the calls below only
    // read and change its procedure, style frame and position.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if current == 0 || current == ours {
            return;
        }
        // Content rectangle before the change, in screen coordinates.
        let mut client = RECT::default();
        if GetClientRect(hwnd, &raw mut client).is_err() {
            return;
        }
        let mut client_origin = POINT::default();
        let _ = ClientToScreen(hwnd, &raw mut client_origin);
        let (x, y) = origin.unwrap_or((client_origin.x, client_origin.y));

        GPUI_WNDPROC.store(current, Ordering::Release);
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ours);
        round_corners(hwnd);
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        if let Err(err) = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags) {
            log::warn!("cannot remove the window frame: {err}");
        }
        // GPUI caches the frame size to turn content sizes into window sizes;
        // it refreshes that cache on WM_SETTINGCHANGE with a non-zero wParam.
        SendMessageW(
            hwnd,
            WM_SETTINGCHANGE,
            Some(WPARAM(SPI_SETWORKAREA.0 as usize)),
            Some(LPARAM(0)),
        );
        // Shrink the window back to the old content rectangle.
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            client.right - client.left,
            client.bottom - client.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Asks DWM (Windows 11) for rounded corners and its shadow, which a window
/// without a non-client frame no longer gets by default, and for no border
/// line, so the light outline does not come back.
fn round_corners(hwnd: HWND) {
    let corner = DWMWCP_ROUND;
    let no_border: u32 = DWMWA_COLOR_NONE;
    let margins = MARGINS {
        cxLeftWidth: 0,
        cxRightWidth: 0,
        cyTopHeight: 0,
        cyBottomHeight: 1,
    };
    // SAFETY: each pointer refers to a local that outlives the call, with the
    // size DWM expects for that attribute. On Windows 10 the calls fail and
    // the window keeps square corners, which is harmless.
    unsafe {
        if let Err(err) = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            dword_size::<DWM_WINDOW_CORNER_PREFERENCE>(),
        ) {
            log::warn!("cannot round the window corners: {err}");
        }
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const no_border).cast(),
            dword_size::<u32>(),
        );
        // A one-pixel sheet of glass keeps the DWM drop shadow on a window
        // whose client area covers the whole frame.
        if let Err(err) = DwmExtendFrameIntoClientArea(hwnd, &raw const margins) {
            log::warn!("cannot keep the window shadow: {err}");
        }
    }
}

/// Size of `T` as the `u32` DWM attribute calls take (always 4 here).
fn dword_size<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(u32::MAX)
}
