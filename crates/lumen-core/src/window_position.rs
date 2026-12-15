//! Where the launcher window opens: the position the user dragged it to,
//! remembered across openings and restarts, and checked against the
//! monitors connected now.
//!
//! Positions are in physical (device) pixels of the virtual screen, the
//! coordinates Windows uses for every monitor whatever its DPI. The window
//! is anchored at its top-left corner: its height grows downwards with the
//! results, so the top edge stays where the user left it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Top-left corner of the window, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPosition {
    pub x: i32,
    pub y: i32,
}

/// A rectangle in physical pixels; `right` and `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PixelRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PixelRect {
    /// A rectangle from its edges.
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// Width in pixels.
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    /// Height in pixels.
    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }

    /// Area shared with `other`, in square pixels (0 if they do not touch).
    fn overlap(self, other: Self) -> i64 {
        let width = i64::from(self.right.min(other.right)) - i64::from(self.left.max(other.left));
        let height = i64::from(self.bottom.min(other.bottom)) - i64::from(self.top.max(other.top));
        if width <= 0 || height <= 0 {
            0
        } else {
            width * height
        }
    }
}

/// A connected monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Monitor {
    /// Platform handle of the monitor (`HMONITOR` on Windows).
    pub id: u64,
    /// The whole monitor.
    pub bounds: PixelRect,
    /// The monitor without the taskbar and docked tool bars.
    pub work_area: PixelRect,
    /// Physical pixels per logical pixel (1.5 at 144 DPI).
    pub scale: f32,
}

/// Size of the window in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowSize {
    pub width: f32,
    /// Height of the search bar alone: the part that must be on a monitor
    /// for the saved position to count as visible.
    pub bar_height: f32,
    /// Height with the tallest results, which must fit in the work area.
    pub max_height: f32,
}

/// Where to open the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The monitor it opens on, see [`Monitor::id`].
    pub monitor: u64,
    /// That monitor's scale, to turn the position into logical pixels.
    pub scale: f32,
    pub position: WindowPosition,
}

/// Physical pixels covered by `logical` pixels at `scale`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "window sizes are a few thousand pixels"
)]
fn physical(logical: f32, scale: f32) -> i32 {
    (logical * scale).round() as i32
}

/// Places the window at `saved` on the monitor that shows most of its search
/// bar, moved just enough for the whole window, at its tallest, to fit in
/// that monitor's work area. `None` when no connected monitor shows any of
/// it (the monitor it was on is gone): open at the default position then.
pub fn place(saved: WindowPosition, monitors: &[Monitor], size: WindowSize) -> Option<Placement> {
    let (overlap, monitor) = monitors
        .iter()
        .map(|monitor| {
            let bar = PixelRect::new(
                saved.x,
                saved.y,
                saved.x.saturating_add(physical(size.width, monitor.scale)),
                saved
                    .y
                    .saturating_add(physical(size.bar_height, monitor.scale)),
            );
            (bar.overlap(monitor.bounds), monitor)
        })
        .max_by_key(|&(overlap, _)| overlap)?;
    if overlap == 0 {
        return None;
    }
    let work = monitor.work_area;
    let width = physical(size.width, monitor.scale);
    let height = physical(size.max_height, monitor.scale);
    Some(Placement {
        monitor: monitor.id,
        scale: monitor.scale,
        position: WindowPosition {
            x: clamp_start(saved.x, width, work.left, work.right),
            y: clamp_start(saved.y, height, work.top, work.bottom),
        },
    })
}

/// Gap between the mouse pointer and a window opened beside it, in
/// logical pixels.
const POINTER_GAP: f32 = 16.;

/// The monitor showing the point `(x, y)`, else the one nearest to it.
pub fn monitor_at(x: i32, y: i32, monitors: &[Monitor]) -> Option<&Monitor> {
    let distance = |m: &&Monitor| {
        let b = m.bounds;
        let dx = i64::from((b.left - x).max(0).max(x - (b.right - 1)));
        let dy = i64::from((b.top - y).max(0).max(y - (b.bottom - 1)));
        dx * dx + dy * dy
    };
    monitors.iter().min_by_key(distance)
}

/// Places a window of `width` × `height` logical pixels beside the mouse
/// pointer at `(x, y)` (physical pixels): below and to the right of it,
/// or on the other side where that runs off the work area of the
/// pointer's monitor, and always inside that work area.
pub fn beside_pointer(
    x: i32,
    y: i32,
    width: f32,
    height: f32,
    monitors: &[Monitor],
) -> Option<Placement> {
    let monitor = monitor_at(x, y, monitors)?;
    let work = monitor.work_area;
    let gap = physical(POINTER_GAP, monitor.scale);
    let width = physical(width, monitor.scale);
    let height = physical(height, monitor.scale);
    let side = |pointer: i32, length: i32, min: i32, max: i32| {
        let after = pointer.saturating_add(gap);
        let start = if after.saturating_add(length) <= max {
            after
        } else {
            pointer.saturating_sub(gap).saturating_sub(length)
        };
        clamp_start(start, length, min, max)
    };
    Some(Placement {
        monitor: monitor.id,
        scale: monitor.scale,
        position: WindowPosition {
            x: side(x, width, work.left, work.right),
            y: side(y, height, work.top, work.bottom),
        },
    })
}

/// Moves a span of `length` starting at `start` inside `min..max`; if it is
/// longer than the range, it starts at `min` (the top or left edge stays
/// visible).
fn clamp_start(start: i32, length: i32, min: i32, max: i32) -> i32 {
    start.min(max.saturating_sub(length)).max(min)
}

impl WindowPosition {
    /// The saved position; `None` if there is none or the file is corrupt.
    pub fn load(path: &Path) -> Option<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .inspect_err(|err| {
                    log::warn!("ignoring corrupt window file {}: {err}", path.display());
                })
                .ok(),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => {
                log::warn!("cannot read window file {}: {err}", path.display());
                None
            }
        }
    }

    /// Writes atomically: to a temporary file first, then renamed over.
    pub fn save(self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let json = serde_json::to_string(&self).expect("a position always serializes");
        let tmp: PathBuf = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
    }

    /// Forgets the saved position (a missing file is not an error).
    pub fn forget(path: &Path) -> Result<()> {
        match std::fs::remove_file(path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(Error::io(path, err)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: WindowSize = WindowSize {
        width: 720.,
        bar_height: 58.,
        max_height: 589.,
    };

    /// A 1920×1080 monitor at `left`, with a 48 px taskbar at the bottom.
    fn monitor(id: u64, left: i32, scale: f32) -> Monitor {
        Monitor {
            id,
            bounds: PixelRect::new(left, 0, left + 1920, 1080),
            work_area: PixelRect::new(left, 0, left + 1920, 1032),
            scale,
        }
    }

    fn at(x: i32, y: i32) -> WindowPosition {
        WindowPosition { x, y }
    }

    #[test]
    fn keeps_a_position_that_fits() {
        let placed = place(at(300, 200), &[monitor(1, 0, 1.)], SIZE).unwrap();
        assert_eq!(placed.monitor, 1);
        assert_eq!(placed.position, at(300, 200));
    }

    #[test]
    fn moves_inside_the_work_area() {
        let monitors = [monitor(1, 0, 1.)];
        // Partly off the right and bottom edges: the whole window, at its
        // tallest, must fit above the taskbar.
        let placed = place(at(1700, 900), &monitors, SIZE).unwrap();
        assert_eq!(placed.position, at(1920 - 720, 1032 - 589));
        // Partly off the left and top edges.
        let placed = place(at(-200, -20), &monitors, SIZE).unwrap();
        assert_eq!(placed.position, at(0, 0));
    }

    #[test]
    fn sizes_follow_the_monitor_scale() {
        let placed = place(at(1700, 900), &[monitor(1, 0, 1.5)], SIZE).unwrap();
        assert_eq!(placed.scale, 1.5);
        assert_eq!(placed.position, at(1920 - 1080, 1032 - 884));
    }

    #[test]
    fn picks_the_monitor_showing_most_of_the_bar() {
        let monitors = [monitor(1, 0, 1.), monitor(2, 1920, 1.25)];
        let placed = place(at(1800, 100), &monitors, SIZE).unwrap();
        assert_eq!(placed.monitor, 2);
        assert_eq!(placed.position, at(1920, 100));
        let placed = place(at(1000, 100), &monitors, SIZE).unwrap();
        assert_eq!(placed.monitor, 1);
        assert_eq!(placed.position, at(1000, 100));
    }

    #[test]
    fn a_disconnected_monitor_means_the_default() {
        // The window was on a second monitor that is no longer there.
        assert_eq!(place(at(2500, 100), &[monitor(1, 0, 1.)], SIZE), None);
        assert_eq!(place(at(0, 0), &[], SIZE), None);
    }

    #[test]
    fn a_window_taller_than_the_work_area_keeps_its_top_visible() {
        let small = Monitor {
            id: 1,
            bounds: PixelRect::new(0, 0, 800, 500),
            work_area: PixelRect::new(0, 0, 800, 460),
            scale: 1.,
        };
        let placed = place(at(50, 300), &[small], SIZE).unwrap();
        assert_eq!(placed.position, at(50, 0));
    }

    #[test]
    fn opens_below_right_of_the_pointer() {
        let placed = beside_pointer(500, 300, 480., 560., &[monitor(1, 0, 1.)]).unwrap();
        assert_eq!(placed.monitor, 1);
        assert_eq!(placed.position, at(516, 316));
    }

    #[test]
    fn flips_to_the_other_side_near_the_edges() {
        // Near the bottom-right corner: above and to the left instead.
        let placed = beside_pointer(1800, 900, 480., 560., &[monitor(1, 0, 1.)]).unwrap();
        assert_eq!(placed.position, at(1800 - 16 - 480, 900 - 16 - 560));
        // Near the bottom only, at 150 %.
        let placed = beside_pointer(100, 1000, 480., 560., &[monitor(1, 0, 1.5)]).unwrap();
        assert_eq!(placed.position, at(124, 1000 - 24 - 840));
    }

    #[test]
    fn stays_in_the_work_area_when_neither_side_fits() {
        let small = Monitor {
            id: 1,
            bounds: PixelRect::new(0, 0, 800, 600),
            work_area: PixelRect::new(0, 0, 800, 560),
            scale: 1.,
        };
        let placed = beside_pointer(400, 300, 480., 560., &[small]).unwrap();
        assert_eq!(placed.position, at(0, 0));
    }

    #[test]
    fn uses_the_monitor_under_the_pointer() {
        let monitors = [monitor(1, 0, 1.), monitor(2, 1920, 1.25)];
        let placed = beside_pointer(2000, 100, 480., 560., &monitors).unwrap();
        assert_eq!(placed.monitor, 2);
        assert_eq!(placed.scale, 1.25);
        assert_eq!(placed.position, at(2020, 120));
        // Outside every monitor: the nearest one.
        assert_eq!(monitor_at(-50, 10, &monitors).unwrap().id, 1);
        assert_eq!(monitor_at(5000, 10, &monitors).unwrap().id, 2);
        assert!(beside_pointer(0, 0, 10., 10., &[]).is_none());
    }

    #[test]
    fn round_trips_through_disk() {
        let dir = std::env::temp_dir().join(format!("lumen-window-{}", std::process::id()));
        let path = dir.join("window.json");
        assert_eq!(WindowPosition::load(&path), None);
        at(-1200, 340).save(&path).unwrap();
        assert_eq!(WindowPosition::load(&path), Some(at(-1200, 340)));
        WindowPosition::forget(&path).unwrap();
        assert_eq!(WindowPosition::load(&path), None);
        WindowPosition::forget(&path).unwrap();
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(WindowPosition::load(&path), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
