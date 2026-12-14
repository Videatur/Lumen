//! The flight panel (`BA251`), like macOS Spotlight: a map with the route
//! and the aircraft, the airline and status, both airports with terminal
//! and gate, and the times.

use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Context, PathBuilder, Rgba, SharedString, Window, canvas, div, point,
    prelude::*, px, rgba, size,
};
use lumen_core::flight::{self, Endpoint, Flight, FlightCode, LatLon, Lookup, Tone, geo};
use lumen_core::{ItemKind, i18n};

use super::Launcher;
use crate::state::AppState;
use crate::ui::theme;

/// Pause in typing before a flight is looked up (`BA2`, `BA25`, `BA251`).
const FLIGHT_DEBOUNCE: Duration = Duration::from_millis(450);
/// Height of the map at the top of the panel.
const MAP_HEIGHT: f32 = 168.0;
/// Width of the map: the panel without its left border.
const MAP_WIDTH: f32 = theme::DETAIL_WIDTH - 1.0;

impl Launcher {
    /// Reads the status of the flight number asked for, downloading it on
    /// a background thread (after a short pause in typing) when missing or
    /// old. A code typed in lower case is only looked up while its row is
    /// selected, so that `a320` never goes online by itself.
    pub(super) fn update_flight(&mut self, cx: &mut Context<'_, Self>) {
        let state = cx.global::<AppState>();
        let Some(code) = state.engine.flight_code(&self.query) else {
            self.flight = None;
            return;
        };
        let (lookup, needs_fetch) = state.flights.lookup(&code);
        let number = code.iata();
        let loading = self.flight_loading.as_deref() == Some(number.as_str());
        if needs_fetch && !loading && self.flight_wanted(&code) {
            let service = state.flights.clone();
            let http = state.http.clone();
            let config = state.config.flights.clone();
            self.flight_loading = Some(number.clone());
            // Open the connection during the pause in typing.
            let (warm_service, warm_http, warm_config) =
                (service.clone(), http.clone(), config.clone());
            cx.background_executor()
                .spawn(async move { warm_service.warm_up(warm_http.as_ref(), &warm_config) })
                .detach();
            let wanted = code.clone();
            self.flight_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FLIGHT_DEBOUNCE).await;
                let still_wanted = this
                    .update(cx, |this, _| {
                        this.flight
                            .as_ref()
                            .is_some_and(|(c, _)| c.iata() == wanted.iata())
                            && this.flight_wanted(&wanted)
                    })
                    .unwrap_or(false);
                if still_wanted {
                    let code = wanted.clone();
                    cx.background_executor()
                        .spawn(async move { service.fetch(http.as_ref(), &config, &code) })
                        .await;
                }
                let _ = this.update(cx, |this, cx| {
                    this.flight_task = None;
                    this.flight_loading = None;
                    if still_wanted {
                        this.refresh(cx);
                    }
                });
            }));
        }
        self.flight = Some((code, lookup));
    }

    /// The flight should be downloaded: named explicitly, or its row is
    /// the selected one.
    fn flight_wanted(&self, code: &FlightCode) -> bool {
        code.explicit
            || self
                .items
                .get(self.selected)
                .is_some_and(|i| i.kind == ItemKind::Flight)
    }

    /// The flight number was named explicitly (it is the top hit).
    pub(super) fn is_explicit_flight(&self) -> bool {
        self.flight.as_ref().is_some_and(|(c, _)| c.explicit)
    }

    pub(super) fn render_flight(code: &FlightCode, lookup: &Lookup) -> AnyElement {
        let t = flight::text();
        let panel = div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col();
        let (glyph, title, detail): (&str, String, SharedString) = match lookup {
            Lookup::Ready(f) => {
                return panel.child(render_ready(f)).into_any_element();
            }
            Lookup::Pending => (
                "✈️",
                format!("{} · {}", code.iata(), code.airline.name),
                t.loading.into(),
            ),
            Lookup::NotFound => ("🔎", t.not_found.to_owned(), code.iata().into()),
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

fn tone_color(tone: Tone) -> Rgba {
    match tone {
        Tone::Good => theme::positive(),
        Tone::Warning => theme::warning(),
        Tone::Bad => theme::negative(),
        Tone::Neutral => theme::muted(),
    }
}

fn render_ready(f: &Flight) -> impl IntoElement + use<> {
    let t = flight::text();
    let now = flight::Timestamp::now();
    let today = flight::local_today();
    let rule = || div().h(px(1.)).flex_none().mx_5().bg(theme::divider());
    let header = render_header(f);
    let airports = div()
        .px_5()
        .py_3()
        .flex()
        .items_center()
        .justify_between()
        .child(render_airport(&f.origin, false))
        .child(
            div()
                .text_size(px(26.))
                .text_color(theme::muted())
                .child("✈"),
        )
        .child(render_airport(&f.destination, true));
    let departed = matches!(
        f.phase,
        flight::Phase::Departed
            | flight::Phase::EnRoute
            | flight::Phase::Approaching
            | flight::Phase::Landed
            | flight::Phase::Diverted
    );
    let arrived = f.phase == flight::Phase::Landed;
    let show_airports = f.route_known || !f.origin.code.is_empty();
    let remaining = f.remaining(now).map(|(left, estimated)| {
        let text = i18n::fill(t.remaining, flight::format_duration(left.as_secs()));
        if estimated { format!("~{text}") } else { text }
    });
    let has_times = f.origin.time().is_some() || f.destination.time().is_some();
    let times = div()
        .px_5()
        .py_3()
        .flex()
        .justify_between()
        .child(time_column(
            today,
            if departed { t.departed } else { t.departure },
            &f.origin,
            false,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .child(time_column(
                    today,
                    if arrived { t.arrived } else { t.arrival },
                    &f.destination,
                    true,
                ))
                .when_some(remaining.clone(), |d, r| {
                    d.child(div().text_size(px(11.)).text_color(theme::muted()).child(r))
                }),
        );
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(render_map(f, now))
        .child(header)
        .child(rule())
        .when(show_airports, |d| d.child(airports))
        .when(!show_airports, |d| d.child(render_route_unknown()))
        .when(has_times, |d| d.child(rule()).child(times))
        .when(!has_times, |d| {
            d.when_some(remaining, |d, r| {
                d.child(rule()).child(
                    div()
                        .px_5()
                        .py_3()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(r),
                )
            })
        })
        .child(div().flex_1())
        .child(
            div()
                .px_5()
                .pb_2()
                .text_size(px(10.))
                .text_color(theme::muted())
                .child(format!("{}: {}", t.data, f.source.credit())),
        )
}

fn render_header(f: &Flight) -> impl IntoElement + use<> {
    let (status, tone) = f.status();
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
                        .child(f.airline.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(f.number.clone()),
                ),
        )
        .child(
            div()
                .flex_none()
                .max_w(px(220.))
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(tone_color(tone))
                        .text_right()
                        .line_clamp(2)
                        .child(status),
                ),
        )
}

/// Only the live aircraft is known (`adsb.fi`), not its route.
fn render_route_unknown() -> impl IntoElement + use<> {
    div()
        .px_5()
        .py_3()
        .text_size(px(13.))
        .text_color(theme::muted())
        .child(flight::text().route_unknown)
}

fn time_column(
    today: flight::Date,
    label: &'static str,
    endpoint: &Endpoint,
    right: bool,
) -> impl IntoElement + use<> {
    let time = endpoint
        .time()
        .map_or_else(|| "—".to_owned(), |m| flight::format_moment(m, today));
    div()
        .flex()
        .flex_col()
        .when(right, Styled::items_end)
        .text_size(px(12.))
        .child(div().text_color(theme::muted()).child(label))
        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(time))
}

fn render_airport(e: &Endpoint, right: bool) -> impl IntoElement + use<> {
    let t = flight::text();
    let mut lines = Vec::new();
    if let Some(terminal) = &e.terminal {
        lines.push(format!("{} {terminal}", t.terminal));
    }
    if let Some(gate) = &e.gate {
        lines.push(format!("{} {gate}", t.gate));
    }
    div()
        .w(px(160.))
        .flex()
        .flex_col()
        .when(right, Styled::items_end)
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .truncate()
                .child(e.city.clone()),
        )
        .child(
            div()
                .text_size(px(34.))
                .font_weight(gpui::FontWeight::BOLD)
                .child(if e.code.is_empty() {
                    "?".to_owned()
                } else {
                    e.code.clone()
                }),
        )
        .children(
            lines
                .into_iter()
                .map(|l| div().text_size(px(12.)).text_color(theme::muted()).child(l)),
        )
}

/// Equirectangular projection of the part of the world around the route,
/// fitted to the map.
#[derive(Debug, Clone, Copy)]
struct View {
    /// Longitude and latitude at the centre of the map.
    lon0: f64,
    lat0: f64,
    /// Pixels per degree of latitude; longitude is scaled by `cos_lat`.
    scale: f64,
    cos_lat: f64,
}

impl View {
    fn fit(points: &[LatLon]) -> Self {
        let (mut lon_min, mut lon_max) = (f64::MAX, f64::MIN);
        let (mut lat_min, mut lat_max) = (f64::MAX, f64::MIN);
        for p in points {
            lon_min = lon_min.min(p.lon);
            lon_max = lon_max.max(p.lon);
            lat_min = lat_min.min(p.lat);
            lat_max = lat_max.max(p.lat);
        }
        let lat0 = f64::midpoint(lat_min, lat_max);
        let lon0 = f64::midpoint(lon_min, lon_max);
        let cos_lat = lat0.to_radians().cos().max(0.35);
        // Room around the route, and never closer than a small country.
        let width = ((lon_max - lon_min) * cos_lat).max(12.0) * 1.35;
        let height = (lat_max - lat_min).max(6.0) * 1.5;
        let scale = (f64::from(MAP_WIDTH) / width).min(f64::from(MAP_HEIGHT) / height);
        Self {
            lon0,
            lat0,
            scale,
            cos_lat,
        }
    }

    /// Position on the map, relative to its top left corner.
    #[allow(clippy::cast_possible_truncation, reason = "pixels")]
    fn project(&self, p: LatLon) -> (f32, f32) {
        let lon = geo::unwrap_lon(self.lon0, p.lon);
        (
            (f64::from(MAP_WIDTH) / 2.0 + (lon - self.lon0) * self.cos_lat * self.scale) as f32,
            (f64::from(MAP_HEIGHT) / 2.0 - (p.lat - self.lat0) * self.scale) as f32,
        )
    }

    /// Longitude span shown, in degrees, for skipping far-away land.
    fn half_lon_span(&self) -> f64 {
        f64::from(MAP_WIDTH) / 2.0 / (self.cos_lat * self.scale)
    }
}

/// The colours of the map (`0xRRGGBBAA`), for the light or dark palette.
struct MapColors {
    ocean: u32,
    land: u32,
    route: u32,
    /// The course ahead when the destination is unknown.
    ahead: u32,
    /// The path flown so far.
    flown: u32,
    /// The ring and the centre of an airport.
    airport: [u32; 2],
    aircraft: u32,
}

impl MapColors {
    const DARK: Self = Self {
        ocean: 0x16_22_30_ff,
        land: 0x2c_3a_48_ff,
        route: 0xff_9f_0a_ff,
        ahead: 0xff_9f_0a_80,
        flown: 0xff_ff_ff_b3,
        airport: [0x1c_1c_1c_ff, 0xf3_f3_f3_ff],
        aircraft: 0xff_ff_ff_ff,
    };
    const LIGHT: Self = Self {
        ocean: 0xdc_e6_f0_ff,
        land: 0xc0_cc_d8_ff,
        route: 0xe0_7a_00_ff,
        ahead: 0xe0_7a_00_80,
        flown: 0x1c_1c_1e_99,
        airport: [0x1c_1c_1e_ff, 0xff_ff_ff_ff],
        aircraft: 0x1c_1c_1e_ff,
    };

    fn current() -> &'static Self {
        if theme::is_light() {
            &Self::LIGHT
        } else {
            &Self::DARK
        }
    }
}
/// Length of the course drawn ahead of an aircraft without destination.
const AHEAD_KM: f64 = 800.0;

/// A line through `points` on the map, if there are two or more.
fn polyline(
    points: &[LatLon],
    width: f32,
    view: View,
    at: impl Fn((f32, f32)) -> gpui::Point<gpui::Pixels>,
) -> Option<gpui::Path> {
    if points.len() < 2 {
        return None;
    }
    let mut line = PathBuilder::stroke(px(width));
    for (i, p) in points.iter().enumerate() {
        let xy = at(view.project(*p));
        if i == 0 {
            line.move_to(xy);
        } else {
            line.line_to(xy);
        }
    }
    line.build().ok()
}

fn render_map(f: &Flight, now: flight::Timestamp) -> AnyElement {
    let aircraft = f.aircraft(now);
    // Without a route (unknown or dropped), the map is centred on the
    // aircraft, with the path flown and the course ahead.
    let ends = f.origin.location.zip(f.destination.location);
    if ends.is_none() && aircraft.is_none() {
        return div().into_any_element();
    }
    let arc = ends.map_or_else(Vec::new, |(from, to)| geo::great_circle(from, to, 96));
    let mut points = arc.clone();
    points.extend(aircraft.map(|(p, _)| p));
    let view = View::fit(&points);
    let mut flown: Vec<LatLon> = f.flown.clone();
    flown.extend(aircraft.filter(|_| !flown.is_empty()).map(|(p, _)| p));
    for i in 1..flown.len() {
        flown[i].lon = geo::unwrap_lon(flown[i - 1].lon, flown[i].lon);
    }
    let ahead = match aircraft {
        Some((p, course)) if ends.is_none() => {
            geo::great_circle(p, geo::travel(p, course, AHEAD_KM), 24)
        }
        _ => Vec::new(),
    };
    let marked: Vec<(&Endpoint, LatLon)> = [&f.origin, &f.destination]
        .into_iter()
        .filter_map(|e| e.location.map(|at| (e, at)))
        .collect();
    let dots: Vec<LatLon> = marked.iter().map(|(_, at)| *at).collect();
    let labels = marked.into_iter().map(|(e, at)| {
        let (x, y) = view.project(at);
        let right_half = x > MAP_WIDTH / 2.0;
        div()
            .absolute()
            .top(px(y - 18.))
            .when(right_half, |d| d.right(px(MAP_WIDTH - x + 6.)))
            .when(!right_half, |d| d.left(px(x + 6.)))
            .text_size(px(11.))
            .text_color(theme::text())
            .child(e.city.clone())
    });
    let colors = MapColors::current();
    let paint = move |bounds: Bounds<gpui::Pixels>, (): (), window: &mut Window, _: &mut App| {
        let origin = bounds.origin;
        let at = |(x, y): (f32, f32)| point(origin.x + px(x), origin.y + px(y));
        window.paint_quad(gpui::fill(bounds, rgba(colors.ocean)));
        paint_land(view, origin, colors.land, window);
        // The route, the course ahead and the path flown.
        for (line, width, color) in [
            (&arc, 2., colors.route),
            (&ahead, 1.5, colors.ahead),
            (&flown, 1.5, colors.flown),
        ] {
            if let Some(path) = polyline(line, width, view, at) {
                window.paint_path(path, rgba(color));
            }
        }
        // The airports.
        for &p in &dots {
            let (x, y) = view.project(p);
            for (r, color) in [(4.5_f32, colors.airport[0]), (3.0, colors.airport[1])] {
                window.paint_quad(
                    gpui::fill(
                        Bounds::new(at((x - r, y - r)), size(px(2. * r), px(2. * r))),
                        rgba(color),
                    )
                    .corner_radii(px(r)),
                );
            }
        }
        // The aircraft, pointing along its course.
        if let Some((position, course)) = aircraft {
            let (cx, cy) = view.project(position);
            let (sin, cos) = course.to_radians().sin_cos();
            let shape = [(0.0, -8.0), (6.0, 7.0), (0.0, 3.5), (-6.0, 7.0)];
            let mut plane = PathBuilder::fill();
            for (i, (x, y)) in shape.iter().enumerate() {
                #[allow(clippy::cast_possible_truncation, reason = "pixels")]
                let xy = at((
                    cx + (x * cos - y * sin) as f32,
                    cy + (x * sin + y * cos) as f32,
                ));
                if i == 0 {
                    plane.move_to(xy);
                } else {
                    plane.line_to(xy);
                }
            }
            plane.close();
            if let Ok(path) = plane.build() {
                window.paint_path(path, rgba(colors.aircraft));
            }
        }
    };
    div()
        .relative()
        .w(px(MAP_WIDTH))
        .h(px(MAP_HEIGHT))
        .flex_none()
        .overflow_hidden()
        .child(canvas(|_, _, _| (), paint).size_full())
        .children(labels)
        .into_any_element()
}

/// The land, repeated around the date line when it is in view.
fn paint_land(view: View, origin: gpui::Point<gpui::Pixels>, land: u32, window: &mut Window) {
    let at = |(x, y): (f32, f32)| point(origin.x + px(x), origin.y + px(y));
    let span = view.half_lon_span() + 30.0;
    for shift in [-360.0, 0.0, 360.0] {
        for ring in geo::land() {
            let visible = ring
                .iter()
                .any(|&(lon, _)| (f64::from(lon) + shift - view.lon0).abs() < span);
            if !visible {
                continue;
            }
            let mut path = PathBuilder::fill();
            for (i, &(lon, lat)) in ring.iter().enumerate() {
                let p = LatLon::new(f64::from(lat), f64::from(lon) + shift);
                let lon = p.lon - view.lon0;
                #[allow(clippy::cast_possible_truncation, reason = "pixels")]
                let xy = (
                    (f64::from(MAP_WIDTH) / 2.0 + lon * view.cos_lat * view.scale) as f32,
                    (f64::from(MAP_HEIGHT) / 2.0 - (p.lat - view.lat0) * view.scale) as f32,
                );
                if i == 0 {
                    path.move_to(at(xy));
                } else {
                    path.line_to(at(xy));
                }
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, rgba(land));
            }
        }
    }
}
