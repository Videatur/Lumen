//! "Pick Color": a full-screen eyedropper with a round magnifying loupe,
//! like the one of macOS.
//!
//! The whole virtual screen is captured once (`BitBlt` with `CAPTUREBLT`)
//! into a top-down 32-bit DIB section; a top-most popup covering every
//! monitor then shows that frozen snapshot, so hover effects do not change
//! under the cursor and our own window is never sampled. Pixels are read
//! straight from the DIB bits.
//!
//! The loupe is centred on the cursor (a crosshair, drawn over it by
//! Windows): its outlined middle cell is the pixel that will be picked. It is drawn in software with antialiased edges (the
//! circle, its ring and the rounded label), then copied to the window.
//!
//! The thread runs per-monitor DPI aware (v2): every coordinate is in
//! physical pixels, which keeps the snapshot, the cursor and the window
//! aligned on mixed-DPI setups. The loupe is scaled to the DPI of the
//! monitor under the cursor.
//!
//! Left click or <kbd>Enter</kbd> picks the pixel under the cursor;
//! <kbd>Esc</kbd>, a right click, losing the foreground or the mouse
//! capture cancel. The arrow keys move the cursor by one pixel
//! (<kbd>Shift</kbd>: ten).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CAPTUREBLT, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DEFAULT_CHARSET, DIB_RGB_COLORS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FW_SEMIBOLD, GdiFlush, GetDC, GetMonitorInfoW, HBITMAP, HDC,
    HGDIOBJ, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, ReleaseDC, SRCCOPY, SelectObject, SetBkMode, SetTextColor,
    SetViewportOrgEx, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    GetSystemMetrics, IDC_CROSS, LoadCursorW, MSG, RegisterClassExW, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, SetCursorPos,
    SetForegroundWindow, ShowWindow, TranslateMessage, UnregisterClassW, WM_ACTIVATEAPP,
    WM_CAPTURECHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

/// Source pixels across the loupe (odd: one is in the middle).
const GRID: i32 = 15;
/// The middle cell.
const HALF: i32 = GRID / 2;
/// Size of a magnified pixel at 96 DPI.
const CELL: i32 = 8;
/// Width of the light ring around the loupe at 96 DPI.
const RING: i32 = 2;
/// Space between the loupe and its label at 96 DPI.
const LABEL_GAP: i32 = 8;
/// Size of the label at 96 DPI.
const LABEL_WIDTH: i32 = 108;
const LABEL_HEIGHT: i32 = 28;
/// Font size of the label at 96 DPI.
const FONT_SIZE: i32 = 14;

const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];
const LABEL_FILL: [u8; 3] = [28, 28, 30];
const LABEL_EDGE: [u8; 3] = [92, 92, 98];

/// Only one picker at a time.
static RUNNING: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The picker of this thread, while its window exists.
    static PICKER: RefCell<Option<Rc<Picker>>> = const { RefCell::new(None) };
}

/// Lets the user pick a pixel anywhere on the screen; blocks until a
/// colour is picked (`Some([r, g, b])`) or the picker is cancelled
/// (`None`). Run it on a thread of its own: it has its own window and
/// message loop.
pub fn pick_color() -> Option<[u8; 3]> {
    if RUNNING.swap(true, Ordering::AcqRel) {
        log::info!("the colour picker is already open");
        return None;
    }
    // SAFETY: changes only this thread's DPI awareness; restored below.
    let previous =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let picked = run();
    if !previous.is_invalid() {
        // SAFETY: as above.
        unsafe { SetThreadDpiAwarenessContext(previous) };
    }
    RUNNING.store(false, Ordering::Release);
    picked
}

fn run() -> Option<[u8; 3]> {
    // SAFETY: plain FFI calls without pointers.
    let bounds = unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        RECT {
            left,
            top,
            right: left + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            bottom: top + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    };
    let snapshot = match Dib::capture(bounds) {
        Ok(snapshot) => snapshot,
        Err(err) => {
            log::error!("colour picker: {err}");
            return None;
        }
    };
    let picker = Rc::new(Picker {
        snapshot,
        origin: POINT {
            x: bounds.left,
            y: bounds.top,
        },
        cursor: Cell::new(None),
        drawn: Cell::new(None),
        pressed: Cell::new(false),
        done: Cell::new(false),
        picked: Cell::new(None),
    });
    PICKER.with_borrow_mut(|p| *p = Some(Rc::clone(&picker)));
    let result = show(&picker, bounds);
    PICKER.with_borrow_mut(|p| *p = None);
    match result {
        Ok(color) => color,
        Err(err) => {
            log::error!("colour picker: {err}");
            None
        }
    }
}

/// Creates the window, runs its message loop until the user is done and
/// destroys it again.
fn show(picker: &Picker, bounds: RECT) -> Result<Option<[u8; 3]>, String> {
    let class = w!("Lumen.ColorPicker");
    // SAFETY: plain FFI calls; `class` is a static string and the window
    // procedure a plain function. The window and its class are destroyed
    // before returning.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let wc = WNDCLASSEXW {
            cbSize: u32::try_from(size_of::<WNDCLASSEXW>()).expect("small struct"),
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        // Fails harmlessly if the class is still registered.
        RegisterClassExW(&raw const wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("Lumen"),
            WS_POPUP,
            bounds.left,
            bounds.top,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| format!("cannot create the window: {e}"))?;

        let mut cursor = POINT::default();
        if GetCursorPos(&raw mut cursor).is_ok() {
            picker.move_to(hwnd, picker.to_client(cursor));
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        SetCapture(hwnd);

        let mut msg = MSG::default();
        while !picker.done.get() {
            // 0 means WM_QUIT, -1 an error.
            if GetMessageW(&raw mut msg, None, 0, 0).0 <= 0 {
                picker.finish(None);
                break;
            }
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
        let _ = ReleaseCapture();
        let _ = DestroyWindow(hwnd);
        let _ = UnregisterClassW(class, Some(instance.into()));
    }
    Ok(picker.picked.get())
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // A short borrow: the handlers below may send messages to this window.
    let picker = PICKER.with_borrow(Option::clone);
    if let Some(picker) = picker
        && let Some(result) = picker.handle(hwnd, message, wparam, lparam)
    {
        return result;
    }
    // SAFETY: forwarding the arguments we received.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// A top-down 32-bit DIB section selected into a memory DC, whose pixels
/// are read and written directly.
struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    /// Top-down BGRA rows, `width * height` pixels, owned by `bitmap`.
    bits: *mut u8,
    width: i32,
    height: i32,
}

impl Dib {
    fn new(width: i32, height: i32) -> Result<Self, String> {
        if width <= 0 || height <= 0 {
            return Err("empty bitmap".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).expect("small struct"),
                biWidth: width,
                // Negative: top-down rows.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: plain GDI calls; every object created here is owned by
        // the returned value (and freed by its `Drop`) or freed on error.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err("CreateCompatibleDC failed".into());
            }
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(
                Some(dc),
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                None,
                0,
            ) {
                Ok(bitmap) if !bits.is_null() => bitmap,
                Ok(bitmap) => {
                    let _ = DeleteObject(bitmap.into());
                    let _ = DeleteDC(dc);
                    return Err("CreateDIBSection returned no pixels".into());
                }
                Err(err) => {
                    let _ = DeleteDC(dc);
                    return Err(format!("CreateDIBSection: {err}"));
                }
            };
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }

    /// The virtual screen as it is now.
    fn capture(bounds: RECT) -> Result<Self, String> {
        let dib = Self::new(bounds.right - bounds.left, bounds.bottom - bounds.top)?;
        // SAFETY: plain GDI calls; the screen DC is released at once.
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return Err("GetDC failed".into());
            }
            let copied = BitBlt(
                dib.dc,
                0,
                0,
                dib.width,
                dib.height,
                Some(screen),
                bounds.left,
                bounds.top,
                SRCCOPY | CAPTUREBLT,
            );
            ReleaseDC(None, screen);
            copied.map_err(|e| format!("cannot capture the screen: {e}"))?;
            let _ = GdiFlush();
        }
        Ok(dib)
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        Some(usize::try_from(y * self.width + x).ok()? * 4)
    }

    /// The colour of the pixel at `x`, `y`.
    #[allow(clippy::many_single_char_names, reason = "coordinates and channels")]
    fn pixel(&self, x: i32, y: i32) -> Option<[u8; 3]> {
        let index = self.index(x, y)?;
        // SAFETY: `bits` holds `width * height` BGRA pixels for as long as
        // `bitmap` lives, and the index was checked against both bounds.
        let [b, g, r] = unsafe { std::ptr::read(self.bits.add(index).cast::<[u8; 3]>()) };
        Some([r, g, b])
    }

    #[allow(clippy::many_single_char_names, reason = "coordinates and channels")]
    fn set_pixel(&mut self, x: i32, y: i32, [r, g, b]: [u8; 3]) {
        if let Some(index) = self.index(x, y) {
            // SAFETY: as in `pixel`; `&mut self` makes the write exclusive.
            unsafe { std::ptr::write(self.bits.add(index).cast::<[u8; 4]>(), [b, g, r, 255]) };
        }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: the objects were created by `new` and are freed once.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Sizes of the loupe and its label, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layout {
    cell: i32,
    ring: i32,
    label_gap: i32,
    label_width: i32,
    label_height: i32,
    font: i32,
}

impl Layout {
    fn for_dpi(dpi: u32) -> Self {
        let dpi = i32::try_from(dpi.clamp(96, 960)).unwrap_or(96);
        let scale = |v: i32| (v * dpi + 48) / 96;
        Self {
            cell: scale(CELL),
            ring: scale(RING),
            label_gap: scale(LABEL_GAP),
            label_width: scale(LABEL_WIDTH),
            label_height: scale(LABEL_HEIGHT),
            font: scale(FONT_SIZE),
        }
    }

    /// Diameter of the loupe.
    const fn loupe(&self) -> i32 {
        GRID * self.cell
    }
}

/// Where the loupe and its label are drawn, in client coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placement {
    /// The square around the circle.
    circle: RECT,
    label: RECT,
    /// Both together: what is repainted.
    block: RECT,
}

/// The loupe centred on `cursor` (the middle of its middle cell is the
/// pointer), even if part of it leaves the screen; the label below it,
/// or above it near the bottom of `bounds` (the monitor), and kept
/// inside them horizontally.
fn place(cursor: POINT, layout: Layout, bounds: RECT) -> Placement {
    let side = layout.loupe();
    let to_middle = HALF * layout.cell + layout.cell / 2;
    let circle = RECT {
        left: cursor.x - to_middle,
        top: cursor.y - to_middle,
        right: cursor.x - to_middle + side,
        bottom: cursor.y - to_middle + side,
    };
    let (width, height) = (layout.label_width, layout.label_height);
    let left = (cursor.x - width / 2)
        .min(bounds.right - width)
        .max(bounds.left);
    let mut top = circle.bottom + layout.label_gap;
    if top + height > bounds.bottom {
        top = circle.top - layout.label_gap - height;
    }
    let label = RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };
    let block = RECT {
        left: circle.left.min(label.left),
        top: circle.top.min(label.top),
        right: circle.right.max(label.right),
        bottom: circle.bottom.max(label.bottom),
    };
    Placement {
        circle,
        label,
        block,
    }
}

/// How much of a pixel at `distance` from the centre a disc of `radius`
/// covers (a one-pixel smooth edge).
fn disc(radius: f64, distance: f64) -> f64 {
    (radius - distance + 0.5).clamp(0., 1.)
}

/// Signed distance from `(x, y)` to a rounded rectangle (negative inside).
fn rounded_rect_distance(x: f64, y: f64, rect: RECT, radius: f64) -> f64 {
    let (left, top) = (f64::from(rect.left), f64::from(rect.top));
    let (right, bottom) = (f64::from(rect.right), f64::from(rect.bottom));
    let (cx, cy) = (f64::midpoint(left, right), f64::midpoint(top, bottom));
    let qx = (x - cx).abs() - ((right - left) / 2. - radius);
    let qy = (y - cy).abs() - ((bottom - top) / 2. - radius);
    qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - radius
}

/// How much of a pixel a shape at signed `distance` covers.
fn coverage(distance: f64) -> f64 {
    (0.5 - distance).clamp(0., 1.)
}

/// `from` moved towards `to` by `amount` (0 to 1).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "rounded and clamped to a byte"
)]
fn mix(from: [u8; 3], to: [u8; 3], amount: f64) -> [u8; 3] {
    if amount <= 0. {
        return from;
    }
    let channel = |a: u8, b: u8| {
        let (a, b) = (f64::from(a), f64::from(b));
        (a + (b - a) * amount.min(1.)).round().clamp(0., 255.) as u8
    };
    [
        channel(from[0], to[0]),
        channel(from[1], to[1]),
        channel(from[2], to[2]),
    ]
}

/// Whether `color` is light (dark lines read better on it).
fn is_light([r, g, b]: [u8; 3]) -> bool {
    u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 128_000
}

/// `#RRGGBB`.
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// The signed client coordinates packed in a mouse message.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the low and high words are the signed coordinates"
)]
fn lparam_point(lparam: LPARAM) -> POINT {
    POINT {
        x: i32::from(lparam.0 as u16 as i16),
        y: i32::from((lparam.0 >> 16) as u16 as i16),
    }
}

struct Picker {
    snapshot: Dib,
    /// Top-left corner of the virtual screen: client coordinates are
    /// screen coordinates minus this, and equal snapshot coordinates.
    origin: POINT,
    /// The pixel under the cursor, in client coordinates.
    cursor: Cell<Option<POINT>>,
    /// Where the loupe was last drawn, and at which size.
    drawn: Cell<Option<(Placement, Layout)>>,
    /// The left button went down on the picker.
    pressed: Cell<bool>,
    /// The user picked a colour or cancelled.
    done: Cell<bool>,
    /// The colour picked (`None` if cancelled).
    picked: Cell<Option<[u8; 3]>>,
}

impl Picker {
    fn to_client(&self, screen: POINT) -> POINT {
        POINT {
            x: screen.x - self.origin.x,
            y: screen.y - self.origin.y,
        }
    }

    fn finish(&self, picked: Option<[u8; 3]>) {
        if !self.done.replace(true) {
            self.picked.set(picked);
        }
    }

    fn pick(&self) {
        let picked = self
            .cursor
            .get()
            .and_then(|point| self.snapshot.pixel(point.x, point.y));
        self.finish(picked);
    }

    /// Bounds of the monitor showing `point` (client coordinates) and its DPI.
    fn monitor(&self, point: POINT) -> (RECT, u32) {
        let screen = POINT {
            x: point.x + self.origin.x,
            y: point.y + self.origin.y,
        };
        let mut info = MONITORINFO {
            cbSize: u32::try_from(size_of::<MONITORINFO>()).expect("small struct"),
            ..Default::default()
        };
        let (mut dpi, mut unused) = (96, 96);
        // SAFETY: `info` and the DPI values are valid out-pointers.
        let found = unsafe {
            let monitor = MonitorFromPoint(screen, MONITOR_DEFAULTTONEAREST);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi, &raw mut unused);
            GetMonitorInfoW(monitor, &raw mut info).as_bool()
        };
        let bounds = if found {
            let r = info.rcMonitor;
            RECT {
                left: r.left - self.origin.x,
                top: r.top - self.origin.y,
                right: r.right - self.origin.x,
                bottom: r.bottom - self.origin.y,
            }
        } else {
            RECT {
                left: 0,
                top: 0,
                right: self.snapshot.width,
                bottom: self.snapshot.height,
            }
        };
        (bounds, dpi)
    }

    /// The cursor is over `point`: the loupe follows it.
    fn move_to(&self, hwnd: HWND, point: POINT) {
        if self.cursor.get() == Some(point) {
            return;
        }
        self.cursor.set(Some(point));
        let (bounds, dpi) = self.monitor(point);
        let layout = Layout::for_dpi(dpi);
        let placement = place(point, layout, bounds);
        // SAFETY: `hwnd` is the picker's window; the rects outlive the calls.
        unsafe {
            if let Some((old, _)) = self.drawn.get() {
                let _ = InvalidateRect(Some(hwnd), Some(&raw const old.block), false);
            }
            let _ = InvalidateRect(Some(hwnd), Some(&raw const placement.block), false);
        }
        self.drawn.set(Some((placement, layout)));
    }

    /// Moves the cursor with the arrow keys.
    fn nudge(&self, dx: i32, dy: i32) {
        // SAFETY: plain FFI calls without pointers.
        let step = if unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0 {
            10
        } else {
            1
        };
        let mut cursor = POINT::default();
        // SAFETY: `cursor` is a valid out-pointer.
        if unsafe { GetCursorPos(&raw mut cursor) }.is_err() {
            return;
        }
        let x =
            (cursor.x + dx * step).clamp(self.origin.x, self.origin.x + self.snapshot.width - 1);
        let y =
            (cursor.y + dy * step).clamp(self.origin.y, self.origin.y + self.snapshot.height - 1);
        // SAFETY: as above; the move arrives as WM_MOUSEMOVE.
        let _ = unsafe { SetCursorPos(x, y) };
    }

    /// Handles `message`; `None` leaves it to `DefWindowProcW`.
    fn handle(&self, hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PAINT => self.paint(hwnd),
            WM_MOUSEMOVE => self.move_to(hwnd, lparam_point(lparam)),
            WM_LBUTTONDOWN => {
                self.pressed.set(true);
                self.move_to(hwnd, lparam_point(lparam));
            }
            WM_LBUTTONUP if self.pressed.get() => {
                self.move_to(hwnd, lparam_point(lparam));
                self.pick();
            }
            WM_RBUTTONDOWN => {}
            WM_RBUTTONUP => self.finish(None),
            WM_KEYDOWN => {
                #[allow(clippy::cast_possible_truncation, reason = "virtual-key codes")]
                let key = wparam.0 as u16;
                match key {
                    k if k == VK_ESCAPE.0 => self.finish(None),
                    k if k == VK_RETURN.0 || k == VK_SPACE.0 => self.pick(),
                    k if k == VK_LEFT.0 => self.nudge(-1, 0),
                    k if k == VK_RIGHT.0 => self.nudge(1, 0),
                    k if k == VK_UP.0 => self.nudge(0, -1),
                    k if k == VK_DOWN.0 => self.nudge(0, 1),
                    _ => return None,
                }
            }
            WM_ACTIVATEAPP if wparam.0 == 0 => self.finish(None),
            WM_CAPTURECHANGED if lparam.0 != hwnd.0 as isize => self.finish(None),
            _ => return None,
        }
        Some(LRESULT(0))
    }

    /// Paints the snapshot and the loupe in the invalid area, through a
    /// back buffer so nothing flickers.
    fn paint(&self, hwnd: HWND) {
        let loupe = match (self.cursor.get(), self.drawn.get()) {
            (Some(cursor), Some((placement, layout))) => self
                .render(cursor, placement, layout)
                .inspect_err(|err| log::warn!("colour picker: {err}"))
                .ok()
                .map(|dib| (dib, placement.block)),
            _ => None,
        };
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: GDI calls on the window's paint DC; the back buffer and
        // every object selected into it are restored and freed below.
        unsafe {
            let hdc = BeginPaint(hwnd, &raw mut ps);
            let area = ps.rcPaint;
            let (width, height) = (area.right - area.left, area.bottom - area.top);
            if width > 0 && height > 0 {
                let back = CreateCompatibleDC(Some(hdc));
                let bitmap = CreateCompatibleBitmap(hdc, width, height);
                let previous = SelectObject(back, bitmap.into());
                // Client coordinates keep working in the back buffer.
                let _ = SetViewportOrgEx(back, -area.left, -area.top, None);
                let _ = BitBlt(
                    back,
                    area.left,
                    area.top,
                    width,
                    height,
                    Some(self.snapshot.dc),
                    area.left,
                    area.top,
                    SRCCOPY,
                );
                if let Some((dib, block)) = &loupe {
                    let _ = BitBlt(
                        back,
                        block.left,
                        block.top,
                        dib.width,
                        dib.height,
                        Some(dib.dc),
                        0,
                        0,
                        SRCCOPY,
                    );
                }
                let _ = SetViewportOrgEx(back, 0, 0, None);
                let _ = BitBlt(
                    hdc,
                    area.left,
                    area.top,
                    width,
                    height,
                    Some(back),
                    0,
                    0,
                    SRCCOPY,
                );
                SelectObject(back, previous);
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(back);
            }
            let _ = EndPaint(hwnd, &raw const ps);
        }
    }

    /// The loupe and its label over the snapshot, the size of
    /// `placement.block`, antialiased.
    fn render(&self, cursor: POINT, placement: Placement, layout: Layout) -> Result<Dib, String> {
        let block = placement.block;
        let mut dib = Dib::new(block.right - block.left, block.bottom - block.top)?;
        let color = self.snapshot.pixel(cursor.x, cursor.y).unwrap_or_default();

        let circle = placement.circle;
        let radius = f64::from(layout.loupe()) / 2.;
        let (cx, cy) = (
            f64::from(circle.left) + radius,
            f64::from(circle.top) + radius,
        );
        let ring = f64::from(layout.ring);
        let label = placement.label;
        let label_radius = f64::from(layout.label_height) / 2.;
        let swatch = self.swatch(label, layout);
        let swatch_radius = f64::from(layout.cell) / 2.;

        for y in block.top..block.bottom {
            for x in block.left..block.right {
                let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                let mut out = self.snapshot.pixel(x, y).unwrap_or_default();

                let distance = (px - cx).hypot(py - cy);
                if distance < radius + 1. {
                    out = mix(out, BLACK, 0.45 * disc(radius, distance));
                    out = mix(out, WHITE, disc(radius - 1., distance));
                    out = mix(out, BLACK, 0.4 * disc(radius - 1. - ring, distance));
                    let inside = disc(radius - 2. - ring, distance);
                    if inside > 0. {
                        let magnified =
                            self.magnified(x - circle.left, y - circle.top, cursor, layout);
                        out = mix(out, magnified, inside);
                    }
                }

                let edge = rounded_rect_distance(px, py, label, label_radius);
                if edge < 1. {
                    out = mix(out, LABEL_EDGE, coverage(edge));
                    out = mix(out, LABEL_FILL, coverage(edge + 1.));
                    let edge = rounded_rect_distance(px, py, swatch, swatch_radius);
                    out = mix(out, WHITE, 0.85 * coverage(edge));
                    out = mix(out, color, coverage(edge + 1.));
                }
                dib.set_pixel(x - block.left, y - block.top, out);
            }
        }
        self.draw_hex(&dib, label, swatch, block, layout, color);
        Ok(dib)
    }

    /// The pixel at `x`, `y` inside the loupe's square: the snapshot
    /// pixel it magnifies, with the grid and the middle cell's outline.
    fn magnified(&self, x: i32, y: i32, cursor: POINT, layout: Layout) -> [u8; 3] {
        let cell = layout.cell;
        let (column, row) = (x.div_euclid(cell), y.div_euclid(cell));
        let source = self
            .snapshot
            .pixel(cursor.x - HALF + column, cursor.y - HALF + row)
            .unwrap_or([24, 24, 24]);

        // The middle cell: white inside a dark line.
        let (low, high) = (HALF * cell - 1, (HALF + 1) * cell);
        let on_border = |inset: i32| {
            let (low, high) = (low + inset, high - inset);
            (low..=high).contains(&x)
                && (low..=high).contains(&y)
                && (x == low || x == high || y == low || y == high)
        };
        if on_border(0) {
            return mix(source, BLACK, 0.8);
        }
        if on_border(1) || on_border(2) {
            return WHITE;
        }

        // A faint grid between the magnified pixels.
        if (x.rem_euclid(cell) == 0 && column > 0) || (y.rem_euclid(cell) == 0 && row > 0) {
            let ink = if is_light(source) { BLACK } else { WHITE };
            return mix(source, ink, 0.18);
        }
        source
    }

    /// The colour swatch at the left of `label`.
    fn swatch(&self, label: RECT, layout: Layout) -> RECT {
        let _ = self;
        let pad = (layout.label_height - layout.font) / 2;
        let side = layout.label_height - 2 * pad;
        let left = label.left + layout.label_height / 3;
        RECT {
            left,
            top: label.top + pad,
            right: left + side,
            bottom: label.top + pad + side,
        }
    }

    /// The hex of `color` after the swatch, with GDI (`ClearType`).
    fn draw_hex(
        &self,
        dib: &Dib,
        label: RECT,
        swatch: RECT,
        block: RECT,
        layout: Layout,
        color: [u8; 3],
    ) {
        let _ = self;
        let pad = (layout.label_height - layout.font) / 2;
        let mut text: Vec<u16> = hex(color).encode_utf16().collect();
        let mut rect = RECT {
            left: swatch.right + pad - block.left,
            top: label.top - block.top,
            right: label.right - pad - block.left,
            bottom: label.bottom - block.top,
        };
        // SAFETY: GDI calls on the DIB's DC; the font is deselected and
        // deleted before returning.
        unsafe {
            let font = CreateFontW(
                -layout.font,
                0,
                0,
                0,
                i32::try_from(FW_SEMIBOLD.0).unwrap_or(600),
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let previous = SelectObject(dib.dc, font.into());
            SetBkMode(dib.dc, TRANSPARENT);
            SetTextColor(dib.dc, COLORREF(0x00FF_FFFF));
            DrawTextW(
                dib.dc,
                &mut text,
                &raw mut rect,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(dib.dc, previous);
            let _ = DeleteObject(font.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn layout() -> Layout {
        Layout::for_dpi(96)
    }

    #[test]
    fn loupe_is_centred_on_the_cursor() {
        let placed = place(POINT { x: 500, y: 400 }, layout(), SCREEN);
        // The middle of the middle cell (7 * 8 + 4 px in) is the pointer.
        assert_eq!(placed.circle.left, 500 - 60);
        assert_eq!(placed.circle.top, 400 - 60);
        assert_eq!(placed.circle.right - placed.circle.left, 120);
        // The label is centred below.
        assert_eq!(placed.label.left, 500 - 54);
        assert_eq!(placed.label.top, placed.circle.bottom + 8);
        assert_eq!(
            placed.block,
            RECT {
                left: 440,
                top: 340,
                right: 560,
                bottom: placed.label.bottom
            }
        );
    }

    #[test]
    fn label_goes_above_near_the_bottom() {
        let placed = place(POINT { x: 500, y: 1050 }, layout(), SCREEN);
        assert_eq!(placed.label.bottom, placed.circle.top - 8);
        assert_eq!(placed.block.top, placed.label.top);
        assert_eq!(placed.block.bottom, placed.circle.bottom);
    }

    #[test]
    fn loupe_may_leave_the_screen_but_the_label_does_not() {
        let placed = place(POINT { x: 2, y: 3 }, layout(), SCREEN);
        assert!(placed.circle.left < 0 && placed.circle.top < 0);
        assert_eq!(placed.label.left, 0);
        // A monitor left of the primary one has negative coordinates.
        let left = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let placed = place(POINT { x: -1, y: 500 }, layout(), left);
        assert_eq!(placed.label.right, 0);
    }

    #[test]
    fn layout_scales_with_dpi() {
        assert_eq!(Layout::for_dpi(96).loupe(), GRID * CELL);
        assert_eq!(Layout::for_dpi(192).loupe(), GRID * CELL * 2);
        assert_eq!(Layout::for_dpi(144).cell, 12);
        // Never smaller than at 96 DPI.
        assert_eq!(Layout::for_dpi(0), Layout::for_dpi(96));
    }

    #[test]
    fn edges_are_smooth() {
        assert!((disc(10., 5.) - 1.).abs() < f64::EPSILON);
        assert!((disc(10., 10.) - 0.5).abs() < f64::EPSILON);
        assert!(disc(10., 11.).abs() < f64::EPSILON);
        let rect = RECT {
            left: 0,
            top: 0,
            right: 100,
            bottom: 20,
        };
        assert!(rounded_rect_distance(50., 10., rect, 10.) < 0.);
        assert!((rounded_rect_distance(50., 0., rect, 10.)).abs() < 1e-9);
        // The corner is rounded: the square corner is outside.
        assert!(rounded_rect_distance(0.5, 0.5, rect, 10.) > 0.);
        assert_eq!(mix([0, 0, 0], [255, 255, 255], 0.5), [128, 128, 128]);
        assert_eq!(mix([10, 20, 30], [255, 255, 255], 0.), [10, 20, 30]);
    }

    #[test]
    fn hex_is_uppercase() {
        assert_eq!(hex([238, 91, 39]), "#EE5B27");
        assert_eq!(hex([0, 10, 255]), "#000AFF");
    }

    #[test]
    fn mouse_coordinates_are_signed() {
        let packed = LPARAM((0xFFFB << 16) | 0xFFFD);
        let point = lparam_point(packed);
        assert_eq!((point.x, point.y), (-3, -5));
    }
}
