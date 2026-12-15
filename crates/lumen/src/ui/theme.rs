//! Colours and metrics of Lumen's windows: dark or light (see
//! [`set_light`]), both a veil over the blurred desktop like Raycast.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Rgba, rgb, rgba};

pub const WINDOW_WIDTH: f32 = 720.0;
pub const INPUT_HEIGHT: f32 = 58.0;
pub const SECTION_HEADER_HEIGHT: f32 = 28.0;
/// One-line result rows (name only, like Spotlight), roomy enough to stay
/// crisp on a 1080p screen at 100 %.
pub const ITEM_HEIGHT: f32 = 36.0;
/// Icons are loaded at this size times the scale factor, never scaled down.
pub const ICON_SIZE: f32 = 24.0;
pub const LIST_PADDING: f32 = 8.0;
pub const MAX_LIST_HEIGHT: f32 = 440.0;
pub const FOOTER_HEIGHT: f32 = 30.0;
/// Side panel previewing the selected result, Spotlight-style: 60% of the
/// window, leaving the result list ~40% as in macOS Spotlight.
pub const DETAIL_WIDTH: f32 = 432.0;
pub const DETAIL_MIN_HEIGHT: f32 = 380.0;
/// The weather panel (conditions, next hours, next days) needs a bit more.
pub const WEATHER_MIN_HEIGHT: f32 = 420.0;
/// Height of the list while a Wikipedia article is selected.
pub const WIKI_MIN_HEIGHT: f32 = 500.0;
/// Height of the list while a flight is selected (map, airports, times).
pub const FLIGHT_MIN_HEIGHT: f32 = 470.0;
/// Height of the list while a stock is selected (chart and figures); not
/// above the tallest panel, so the window never grows for it.
pub const STOCK_MIN_HEIGHT: f32 = 420.0;
/// Height of the list while a place is selected (map, details, buttons):
/// the tallest panel's, so the window never grows for it.
pub const PLACE_MIN_HEIGHT: f32 = WIKI_MIN_HEIGHT;
/// The tallest the window gets (the list at its tallest), which must fit
/// on screen wherever the user dragged the window.
pub const MAX_WINDOW_HEIGHT: f32 = INPUT_HEIGHT
    + 1.
    + MAX_LIST_HEIGHT
        .max(DETAIL_MIN_HEIGHT)
        .max(WEATHER_MIN_HEIGHT)
        .max(WIKI_MIN_HEIGHT)
        .max(FLIGHT_MIN_HEIGHT)
        .max(PLACE_MIN_HEIGHT)
    + FOOTER_HEIGHT;
/// Edge of the large picture in the preview panel.
pub const PREVIEW_SIZE: f32 = 128.0;
pub const FONT_FAMILY: &str = "Segoe UI";
/// Monospace font of the snippet code (installed with every Windows).
pub const CODE_FONT_FAMILY: &str = "Consolas";

/// Whether the windows are light (see [`set_light`]).
static LIGHT: AtomicBool = AtomicBool::new(false);

/// Switches every colour below to the light or the dark palette. The
/// windows pick it up at their next paint.
pub fn set_light(light: bool) {
    LIGHT.store(light, Ordering::Relaxed);
}

/// Whether the light palette is in use.
pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

/// `light` with the light palette, `dark` with the dark one.
fn pick<T>(light: T, dark: T) -> T {
    if is_light() { light } else { dark }
}

/// Veil over the raw blur, like Raycast for Windows: dark, the blurred
/// wallpaper keeps its colours, darkened to ~35%; light, it is washed
/// to a near-white that still shows its tint.
pub fn background() -> Rgba {
    pick(rgba(0xf4_f4_f6_bb), rgba(0x0a_0a_0e_a6))
}

pub fn divider() -> Rgba {
    pick(rgba(0x00_00_00_14), rgba(0xff_ff_ff_14))
}

pub fn text() -> Rgba {
    pick(rgb(0x1c_1c_1e), rgb(0xf3_f3_f3))
}

pub fn muted() -> Rgba {
    pick(rgb(0x6b_6b_70), rgb(0x9a_9a_9a))
}

pub fn accent() -> Rgba {
    pick(rgb(0x00_67_c0), rgb(0x4c_c2_ff))
}

pub fn warning() -> Rgba {
    pick(rgb(0xb2_5e_00), rgb(0xff_b8_4d))
}

/// Something that went well (a flight on time).
pub fn positive() -> Rgba {
    pick(rgb(0x1a_8f_3a), rgb(0x004c_d964))
}

/// Something that went wrong (a cancelled flight).
pub fn negative() -> Rgba {
    pick(rgb(0xd7_00_15), rgb(0xff_5f_57))
}

/// The selected row: a neutral highlight, not the accent.
pub fn selected() -> Rgba {
    pick(rgba(0x00_00_00_14), rgba(0xff_ff_ff_1f))
}

pub fn hover() -> Rgba {
    pick(rgba(0x00_00_00_0b), rgba(0xff_ff_ff_0f))
}

pub fn icon_background() -> Rgba {
    pick(rgba(0x00_00_00_0f), rgba(0xff_ff_ff_1a))
}

/// The track of a switch that is off.
pub fn switch_off() -> Rgba {
    pick(rgba(0x00_00_00_26), rgba(0xff_ff_ff_1a))
}

/// The knob of a switch.
pub fn switch_knob() -> Rgba {
    pick(rgb(0xff_ff_ff), rgb(0xf3_f3_f3))
}

/// Text of Markdown quotes in notes.
pub fn quote() -> Rgba {
    pick(rgb(0x4a_4a_4f), rgb(0xc4_c4_c4))
}

/// Behind inline code and code blocks in notes.
pub fn code_background() -> Rgba {
    pick(rgba(0x00_00_00_0d), rgba(0xff_ff_ff_12))
}

/// Text drawn on an accent fill (a ticked task box).
pub fn on_accent() -> Rgba {
    pick(rgb(0xff_ff_ff), rgb(0x10_10_10))
}

/// The bar left of a quote.
pub fn quote_bar() -> Rgba {
    pick(rgba(0x00_00_00_40), rgba(0xff_ff_ff_40))
}

/// A horizontal rule.
pub fn rule() -> Rgba {
    pick(rgba(0x00_00_00_26), rgba(0xff_ff_ff_2a))
}

/// A guide line on a chart (a stock's previous close).
pub fn chart_guide() -> Rgba {
    pick(rgba(0x00_00_00_59), rgba(0xff_ff_ff_55))
}

/// The volume bars under a stock chart.
pub fn chart_volume() -> Rgba {
    pick(rgba(0x00_00_00_33), rgba(0xff_ff_ff_40))
}
