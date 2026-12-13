//! The monitors connected now, for placing the launcher window.

use lumen_core::window_position::{Monitor, PixelRect};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::BOOL;

/// Every connected monitor, with its work area and DPI scale, in the
/// physical pixels of the virtual screen.
pub fn monitors() -> Vec<Monitor> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only runs during the call and receives the
    // pointer to `handles`, which outlives it.
    let enumerated = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM((&raw mut handles) as isize),
        )
    };
    if !enumerated.as_bool() {
        log::warn!("cannot enumerate the monitors");
    }
    handles.into_iter().filter_map(monitor).collect()
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    handles: LPARAM,
) -> BOOL {
    // SAFETY: `handles` is the `Vec` passed by `monitors`, borrowed for the
    // duration of `EnumDisplayMonitors`.
    let handles = unsafe { &mut *(handles.0 as *mut Vec<HMONITOR>) };
    handles.push(monitor);
    true.into()
}

fn monitor(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFO {
        cbSize: u32::try_from(size_of::<MONITORINFO>()).ok()?,
        ..Default::default()
    };
    // SAFETY: `info` is a local with `cbSize` set, as the call requires.
    if !unsafe { GetMonitorInfoW(handle, &raw mut info) }.as_bool() {
        return None;
    }
    let (mut dpi_x, mut dpi_y) = (0, 0);
    // SAFETY: both pointers refer to locals that outlive the call.
    unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y) }.ok()?;
    #[allow(clippy::cast_precision_loss, reason = "a DPI value")]
    let scale = dpi_x as f32 / 96.;
    Some(Monitor {
        id: handle.0 as u64,
        bounds: rect(info.rcMonitor),
        work_area: rect(info.rcWork),
        scale,
    })
}

const fn rect(r: RECT) -> PixelRect {
    PixelRect::new(r.left, r.top, r.right, r.bottom)
}
