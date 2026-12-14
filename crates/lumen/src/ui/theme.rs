//! Colours and metrics of the launcher (dark, Windows 11-like).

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
/// The tallest the window gets (the list at its tallest), which must fit
/// on screen wherever the user dragged the window.
pub const MAX_WINDOW_HEIGHT: f32 = INPUT_HEIGHT
    + 1.
    + MAX_LIST_HEIGHT
        .max(DETAIL_MIN_HEIGHT)
        .max(WEATHER_MIN_HEIGHT)
        .max(WIKI_MIN_HEIGHT)
        .max(FLIGHT_MIN_HEIGHT)
    + FOOTER_HEIGHT;
/// Edge of the large picture in the preview panel.
pub const PREVIEW_SIZE: f32 = 128.0;
pub const FONT_FAMILY: &str = "Segoe UI";
/// Monospace font of the snippet code (installed with every Windows).
pub const CODE_FONT_FAMILY: &str = "Consolas";

pub fn background() -> Rgba {
    rgba(0x1c_1c_1c_e8)
}

pub fn divider() -> Rgba {
    rgba(0xff_ff_ff_14)
}

pub fn text() -> Rgba {
    rgb(0xf3_f3_f3)
}

pub fn muted() -> Rgba {
    rgb(0x9a_9a_9a)
}

pub fn accent() -> Rgba {
    rgb(0x4c_c2_ff)
}

pub fn warning() -> Rgba {
    rgb(0xff_b8_4d)
}

pub fn selected() -> Rgba {
    rgba(0x4c_c2_ff_33)
}

pub fn hover() -> Rgba {
    rgba(0xff_ff_ff_0f)
}

pub fn icon_background() -> Rgba {
    rgba(0xff_ff_ff_1a)
}

/// Text of Markdown quotes in notes.
pub fn quote() -> Rgba {
    rgb(0xc4_c4_c4)
}

/// Behind inline code and code blocks in notes.
pub fn code_background() -> Rgba {
    rgba(0xff_ff_ff_12)
}

/// Text drawn on an accent fill (a ticked task box).
pub fn on_accent() -> Rgba {
    rgb(0x10_10_10)
}

/// The bar left of a quote.
pub fn quote_bar() -> Rgba {
    rgba(0xff_ff_ff_40)
}

/// A horizontal rule.
pub fn rule() -> Rgba {
    rgba(0xff_ff_ff_2a)
}
