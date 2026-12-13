//! Where the launcher window opens: where the user last dragged it, if that
//! is still on a connected monitor, else the top-centre of the primary
//! display (see [`lumen_core::window_position`]).

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use gpui::{App, Bounds, DisplayId, Pixels, point, px, size};
use lumen_core::Config;
use lumen_core::window_position::{self, WindowPosition, WindowSize};

use super::theme;

const SIZE: WindowSize = WindowSize {
    width: theme::WINDOW_WIDTH,
    bar_height: theme::INPUT_HEIGHT,
    max_height: theme::MAX_WINDOW_HEIGHT,
};

/// The saved position and its file. A plain static, not a GPUI global: the
/// end of a drag is reported from inside the window procedure.
struct Saved {
    path: Option<PathBuf>,
    position: Option<WindowPosition>,
}

static SAVED: Mutex<Saved> = Mutex::new(Saved {
    path: None,
    position: None,
});

fn saved() -> MutexGuard<'static, Saved> {
    SAVED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Loads the saved position and starts remembering where the window is
/// dragged. Call once, before the launcher first opens.
pub fn init() {
    let path = Config::window_path();
    let position = path.as_deref().and_then(WindowPosition::load);
    *saved() = Saved { path, position };
    lumen_windows::on_window_moved(remember);
}

/// The end of a drag: the window's top-left corner in physical pixels.
fn remember(x: i32, y: i32) {
    let position = WindowPosition { x, y };
    let mut saved = saved();
    saved.position = Some(position);
    if let Some(path) = &saved.path
        && let Err(err) = position.save(path)
    {
        log::warn!("cannot save the window position: {err}");
    }
}

/// Goes back to the default position.
pub fn reset() {
    let mut saved = saved();
    saved.position = None;
    if let Some(path) = &saved.path
        && let Err(err) = WindowPosition::forget(path)
    {
        log::warn!("cannot forget the window position: {err}");
    }
}

/// Where a launcher opening now goes.
pub struct LauncherPlacement {
    /// With only the search bar, in the logical pixels of `display_id`.
    pub bounds: Bounds<Pixels>,
    /// The display of `bounds` (GPUI's logical pixels are per display:
    /// physical pixels divided by that display's scale); `None` for the
    /// primary one.
    pub display_id: Option<DisplayId>,
    /// The exact top-left corner, in physical pixels, for a remembered
    /// position.
    pub origin: Option<(i32, i32)>,
}

pub fn launcher_placement(cx: &App) -> LauncherPlacement {
    let window_size = size(px(theme::WINDOW_WIDTH), px(theme::INPUT_HEIGHT));
    let saved = saved().position;
    if let Some(saved) = saved
        && let Some(placement) = window_position::place(saved, &lumen_windows::monitors(), SIZE)
    {
        #[allow(clippy::cast_precision_loss, reason = "screen coordinates")]
        let origin = point(
            px(placement.position.x as f32 / placement.scale),
            px(placement.position.y as f32 / placement.scale),
        );
        return LauncherPlacement {
            bounds: Bounds::new(origin, window_size),
            display_id: Some(DisplayId::new(placement.monitor)),
            origin: Some((placement.position.x, placement.position.y)),
        };
    }
    // Top-centre of the primary display, like Spotlight.
    let bounds = match cx.primary_display() {
        Some(display) => {
            let area = display.bounds();
            let x = area.origin.x + (area.size.width - window_size.width) / 2.;
            let y = area.origin.y + area.size.height * 0.2;
            Bounds::new(point(x, y), window_size)
        }
        None => Bounds::centered(None, window_size, cx),
    };
    LauncherPlacement {
        bounds,
        display_id: None,
        origin: None,
    }
}
