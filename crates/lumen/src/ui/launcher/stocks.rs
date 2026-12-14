//! The stock panel (`AAPL`), like macOS Spotlight: symbol, company, price
//! and change, the day's chart against the previous close with the volume
//! under it, and the day's and year's figures.

use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Context, PathBuilder, Rgba, SharedString, Window, canvas, div, point,
    prelude::*, px, rgba, size,
};
use lumen_core::ItemKind;
use lumen_core::stocks::{self, Lookup, Quote, StockQuery};

use super::Launcher;
use crate::state::AppState;
use crate::ui::theme;

/// Pause in typing before a quote is looked up (`AA`, `AAP`, `AAPL`).
const STOCK_DEBOUNCE: Duration = Duration::from_millis(450);
/// Side padding of the panel's content (`px_5`).
const PAD: f32 = 20.0;
/// Room right of the chart for the high and low.
const LABELS_WIDTH: f32 = 64.0;
const CHART_WIDTH: f32 = theme::DETAIL_WIDTH - 1.0 - 2.0 * PAD - LABELS_WIDTH;
const CHART_HEIGHT: f32 = 112.0;
/// The volume bars under the chart.
const VOLUME_HEIGHT: f32 = 16.0;
/// Seconds per chart point (5-minute bars).
const BAR_SECS: i64 = 300;

/// A rising stock (`0xRRGGBB`), darker on the light palette for contrast.
fn up() -> u32 {
    if theme::is_light() {
        0x24_8a_3d
    } else {
        0x30_d1_58
    }
}

/// A falling stock (`0xRRGGBB`).
fn down() -> u32 {
    if theme::is_light() {
        0xd7_00_15
    } else {
        0xff_45_3a
    }
}

impl Launcher {
    /// Reads the quote asked for, downloading it on a background thread
    /// (after a short pause in typing) when missing or old. A symbol typed
    /// in lower case is only looked up while its row is selected, so that
    /// `meta` never goes online by itself.
    pub(super) fn update_stock(&mut self, cx: &mut Context<'_, Self>) {
        let state = cx.global::<AppState>();
        let Some(query) = state.engine.stock_query(&self.query) else {
            self.stock = None;
            return;
        };
        let (lookup, needs_fetch) = state.stocks.lookup(&query);
        let key = query.key();
        let loading = self.stock_loading.as_deref() == Some(key.as_str());
        if needs_fetch && !loading && self.stock_wanted(&query) {
            let service = state.stocks.clone();
            let http = state.http.clone();
            let config = state.config.stocks.clone();
            self.stock_loading = Some(key.clone());
            // Open the connection during the pause in typing.
            let (warm_service, warm_http) = (service.clone(), http.clone());
            cx.background_executor()
                .spawn(async move { warm_service.warm_up(warm_http.as_ref()) })
                .detach();
            let wanted = query.clone();
            self.stock_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(STOCK_DEBOUNCE).await;
                let still_wanted = this
                    .update(cx, |this, _| {
                        this.stock.as_ref().is_some_and(|(q, _)| q.key() == key)
                            && this.stock_wanted(&wanted)
                    })
                    .unwrap_or(false);
                if still_wanted {
                    let query = wanted.clone();
                    cx.background_executor()
                        .spawn(async move { service.fetch(http.as_ref(), &config, &query) })
                        .await;
                }
                let _ = this.update(cx, |this, cx| {
                    this.stock_task = None;
                    this.stock_loading = None;
                    if still_wanted {
                        this.refresh(cx);
                    }
                });
            }));
        }
        self.stock = Some((query, lookup));
    }

    /// The quote should be downloaded: asked for explicitly, or its row is
    /// the selected one.
    fn stock_wanted(&self, query: &StockQuery) -> bool {
        query.explicit
            || self
                .items
                .get(self.selected)
                .is_some_and(|i| i.kind == ItemKind::Stock)
    }

    /// The stock was asked for explicitly (it is the top hit).
    pub(super) fn is_explicit_stock(&self) -> bool {
        self.stock.as_ref().is_some_and(|(q, _)| q.explicit)
    }

    pub(super) fn render_stock(query: &StockQuery, lookup: &Lookup) -> AnyElement {
        let t = stocks::text();
        let panel = div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col();
        let (glyph, title, detail): (&str, String, SharedString) = match lookup {
            Lookup::Ready(quote) => return panel.child(render_ready(quote)).into_any_element(),
            Lookup::Pending => ("📈", query.label(), t.loading.into()),
            Lookup::NotFound => ("🔎", t.not_found.to_owned(), query.label().into()),
            Lookup::Failed(error) => ("⚠️", t.unavailable.to_owned(), error.clone().into()),
        };
        panel
            .items_center()
            .justify_center()
            .gap_2()
            .px_6()
            .child(div().text_size(px(48.)).child(glyph))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_center()
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .text_center()
                    .line_clamp(3)
                    .child(detail),
            )
            .into_any_element()
    }
}

fn trend_color(q: &Quote) -> Rgba {
    gpui::rgb(if q.is_up() { up() } else { down() })
}

fn with_alpha(color: u32, alpha: u8) -> Rgba {
    rgba((color << 8) | u32::from(alpha))
}

fn render_ready(q: &Quote) -> impl IntoElement + use<> {
    let t = stocks::text();
    let rule = || div().h(px(1.)).flex_none().mx_5().bg(theme::divider());
    let price = |x: Option<f64>| x.map_or_else(|| "—".to_owned(), |x| q.format_price(x));
    let volume = |x: Option<f64>| x.map_or_else(|| "—".to_owned(), stocks::format_volume);
    let pe = q.pe.map_or_else(
        || "—".to_owned(),
        |pe| lumen_core::i18n::format_fixed(pe, 2),
    );
    let left = [
        (t.open_price, price(q.open)),
        (t.volume, volume(q.volume)),
        (t.pe, pe),
    ];
    let right = [
        (t.high_52w, price(q.high_52w)),
        (t.low_52w, price(q.low_52w)),
        (t.avg_volume, volume(q.avg_volume)),
    ];
    let url = stocks::quote_page(&q.symbol);
    let credit = if q.pe.is_some() {
        "Yahoo Finance · Finnhub"
    } else {
        "Yahoo Finance"
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(render_header(q))
        .child(rule())
        .child(render_chart(q))
        .child(rule())
        .child(
            div()
                .px_5()
                .py_3()
                .flex()
                .gap_6()
                .child(stat_column(left))
                .child(stat_column(right)),
        )
        .child(div().flex_1())
        .child(rule())
        .child(
            div()
                .id("stock-see-more")
                .px_5()
                .py_2()
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .hover(|d| d.bg(theme::hover()))
                .on_click(move |_, _, cx: &mut App| cx.open_url(&url))
                .child(div().text_size(px(13.)).child(t.see_more))
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(theme::muted())
                        .child(format!("{}: {credit}", t.data)),
                ),
        )
}

fn render_header(q: &Quote) -> impl IntoElement + use<> {
    let t = stocks::text();
    let state = if q.is_trading(stocks_now()) {
        t.market_open
    } else {
        t.market_closed
    };
    let range = |label: &str, x: Option<f64>| {
        x.map(|x| {
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(format!("{label}: {}", q.format_price(x)))
        })
    };
    let subtitle = [q.name.as_str(), q.exchange.as_str(), q.currency.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    div()
        .px_5()
        .py_3()
        .flex()
        .items_start()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .truncate()
                        .child(q.symbol.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .truncate()
                        .child(subtitle),
                )
                .children(range(t.high, q.high))
                .children(range(t.low, q.low)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(state),
                )
                .child(
                    div()
                        .text_size(px(32.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(q.format_price(q.price)),
                )
                .children(q.format_change().map(|change| {
                    div()
                        .text_size(px(13.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(trend_color(q))
                        .child(change)
                })),
        )
}

fn stocks_now() -> lumen_core::flight::Timestamp {
    lumen_core::flight::Timestamp::now()
}

fn stat_column(rows: [(&'static str, String); 3]) -> impl IntoElement + use<> {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap_1()
        .children(rows.into_iter().map(|(label, value)| {
            div()
                .flex()
                .justify_between()
                .gap_2()
                .text_size(px(12.))
                .child(div().text_color(theme::muted()).child(label))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(value))
        }))
}

/// The time span and value range drawn by the chart.
#[derive(Debug, Clone, Copy)]
struct Frame {
    start: i64,
    end: i64,
    low: f64,
    high: f64,
}

impl Frame {
    fn fit(q: &Quote) -> Option<Self> {
        let (first, last) = (q.points.first()?.0, q.points.last()?.0);
        let (start, end) = q.session.map_or((first, last + BAR_SECS), |s| {
            (s.start.as_second().min(first), s.end.as_second().max(last))
        });
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for &(_, v) in &q.points {
            low = low.min(v);
            high = high.max(v);
        }
        if let Some(previous) = q.previous_close {
            low = low.min(previous);
            high = high.max(previous);
        }
        let margin = ((high - low) * 0.08).max(high.abs() * 1e-4);
        Some(Self {
            start,
            end: end.max(start + BAR_SECS),
            low: low - margin,
            high: high + margin,
        })
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "pixels"
    )]
    fn x(&self, t: i64) -> f32 {
        ((t - self.start) as f64 / (self.end - self.start) as f64 * f64::from(CHART_WIDTH)) as f32
    }

    #[allow(clippy::cast_possible_truncation, reason = "pixels")]
    fn y(&self, v: f64) -> f32 {
        ((self.high - v) / (self.high - self.low) * f64::from(CHART_HEIGHT)) as f32
    }
}

/// The hours of the session under the chart, in the exchange's time: every
/// hour, or every other one in a long session.
fn hour_marks(frame: Frame, utc_offset: i64) -> Vec<(f32, String)> {
    let span_hours = (frame.end - frame.start) / 3600;
    let every = if span_hours > 5 { 2 } else { 1 };
    let local_start = frame.start + utc_offset;
    let mut hour = local_start.div_euclid(3600) + 1;
    let mut marks = Vec::new();
    while (hour * 3600 - utc_offset) < frame.end {
        let h = hour.rem_euclid(24);
        if h % every == 0 {
            marks.push((frame.x(hour * 3600 - utc_offset), h.to_string()));
        }
        hour += 1;
    }
    marks
}

fn render_chart(q: &Quote) -> AnyElement {
    let Some(frame) = Frame::fit(q) else {
        return div().h(px(12.)).into_any_element();
    };
    let color = if q.is_up() { up() } else { down() };
    let chart = Chart {
        frame,
        color,
        points: q.points.clone(),
        volumes: q.volumes.clone(),
        previous: q.previous_close,
    };
    let high = q.points.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    let low = q.points.iter().map(|p| p.1).fold(f64::MAX, f64::min);
    let marks = hour_marks(frame, q.utc_offset_secs);
    let paint = move |bounds: Bounds<gpui::Pixels>, (): (), window: &mut Window, _: &mut App| {
        paint_chart(&chart, bounds.origin, window);
    };
    let label = |text: String| {
        div()
            .text_size(px(11.))
            .text_color(theme::muted())
            .child(text)
    };
    let hours = marks.into_iter().map(|(x, text)| {
        div()
            .absolute()
            .top(px(CHART_HEIGHT + 3.))
            .left(px(x - 10.))
            .w(px(20.))
            .text_center()
            .text_size(px(11.))
            .text_color(theme::muted())
            .child(text)
    });
    div()
        .px_5()
        .py_3()
        .flex()
        .child(
            div()
                .relative()
                .w(px(CHART_WIDTH))
                .h(px(CHART_HEIGHT + 22.0 + VOLUME_HEIGHT))
                .flex_none()
                .child(canvas(|_, _, _| (), paint).size_full())
                .children(hours),
        )
        .child(
            div()
                .w(px(LABELS_WIDTH))
                .h(px(CHART_HEIGHT))
                .flex()
                .flex_col()
                .justify_between()
                .items_end()
                .when(high > f64::MIN, |d| {
                    d.child(label(q.format_price(high)))
                        .child(label(q.format_price(low)))
                }),
        )
        .into_any_element()
}

/// What the chart's canvas paints.
struct Chart {
    frame: Frame,
    color: u32,
    points: Vec<(i64, f64)>,
    volumes: Vec<(i64, f64)>,
    previous: Option<f64>,
}

/// The line and the area under it, the previous close dashed, and the
/// volume bars under the chart.
fn paint_chart(chart: &Chart, origin: gpui::Point<gpui::Pixels>, window: &mut Window) {
    let Chart {
        frame,
        color,
        points,
        volumes,
        previous,
    } = chart;
    let (frame, color, previous) = (*frame, *color, *previous);
    let at = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
    let xy: Vec<(f32, f32)> = points
        .iter()
        .map(|&(t, v)| (frame.x(t), frame.y(v)))
        .collect();
    // The area under the line, then the line.
    if xy.len() >= 2 {
        let mut area = PathBuilder::fill();
        area.move_to(at(xy[0].0, CHART_HEIGHT));
        for &(x, y) in &xy {
            area.line_to(at(x, y));
        }
        area.line_to(at(xy[xy.len() - 1].0, CHART_HEIGHT));
        area.close();
        if let Ok(path) = area.build() {
            window.paint_path(path, with_alpha(color, 0x2a));
        }
        let mut line = PathBuilder::stroke(px(1.5));
        for (i, &(x, y)) in xy.iter().enumerate() {
            if i == 0 {
                line.move_to(at(x, y));
            } else {
                line.line_to(at(x, y));
            }
        }
        if let Ok(path) = line.build() {
            window.paint_path(path, gpui::rgb(color));
        }
    }
    // The previous close, dashed.
    if let Some(previous) = previous {
        let y = frame.y(previous);
        let mut x = 0.0;
        while x < CHART_WIDTH {
            window.paint_quad(gpui::fill(
                Bounds::new(at(x, y), size(px(4.), px(1.))),
                theme::chart_guide(),
            ));
            x += 8.0;
        }
    }
    // The volume of each bar, under the chart.
    let max_volume = volumes.iter().map(|v| v.1).fold(0.0, f64::max);
    if max_volume > 0.0 {
        let bar = (frame.x(frame.start + BAR_SECS) - 1.0).max(1.0);
        for &(t, v) in volumes {
            #[allow(clippy::cast_possible_truncation, reason = "pixels")]
            let h = ((v / max_volume) * f64::from(VOLUME_HEIGHT)) as f32;
            let top = CHART_HEIGHT + 22.0 + VOLUME_HEIGHT - h;
            window.paint_quad(gpui::fill(
                Bounds::new(at(frame.x(t), top), size(px(bar), px(h.max(0.5)))),
                theme::chart_volume(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_of_a_new_york_session() {
        // 9:30-16:00 EST.
        let frame = Frame {
            start: 1_796_999_400,
            end: 1_797_022_800,
            low: 0.0,
            high: 1.0,
        };
        let marks: Vec<String> = hour_marks(frame, -18_000)
            .into_iter()
            .map(|m| m.1)
            .collect();
        assert_eq!(marks, ["10", "12", "14"]);
        let first = hour_marks(frame, -18_000)[0].0;
        assert!((first - CHART_WIDTH / 13.0).abs() < 0.5, "{first}");
    }
}
