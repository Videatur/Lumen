//! The place panel (`mappa Colosseo`, or `mappa` + <kbd>Tab</kbd> then
//! the place), like macOS Spotlight: the map with a pin across the top,
//! the name, then phone, website, address, category and opening hours,
//! and buttons for directions to and from the place.
//!
//! The map is drawn once per place from Geoapify's tiles (cached on
//! disk), stitched into one picture off the UI thread and kept in the
//! preview cache.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, PathBuilder, SharedString, Window, canvas,
    div, img, point, prelude::*, px, rgb, rgba, size,
};
use image::RgbaImage;
use lumen_core::maps::tiles::{self, Style, TileCache};
use lumen_core::maps::{self, Details, DetailsLookup, Lookup, Place, PlaceQuery};
use lumen_core::platform::HttpClient;
use lumen_core::sections::Section;
use lumen_core::{ItemKind, SearchItem, i18n};

use super::{Launcher, tag, theme};
use crate::icons;
use crate::state::AppState;

/// Pause in typing before a place is searched (`mappa Col`, `mappa Colo`…):
/// every request counts against the daily allowance.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(400);
/// Pause before the details of the selected place are asked, so moving
/// through the rows does not ask for each one.
const DETAILS_DEBOUNCE: Duration = Duration::from_millis(200);
/// The map across the top of the panel: the panel without its left border.
const MAP_WIDTH: f32 = theme::DETAIL_WIDTH - 1.0;
const MAP_HEIGHT: f32 = 190.0;
/// Tiles are `@2x`: twice the logical pixels.
const MAP_SCALE: f64 = 2.0;
/// The pin, Apple's red.
const PIN: u32 = 0x00ff_3b30;
const LABEL_WIDTH: f32 = 96.0;

/// The maps tag and the place asked for.
#[derive(Default)]
pub(super) struct MapsState {
    /// The tag (`mappa` + Tab): the query is a place.
    pub tagged: bool,
    /// The place asked for, and what is known about it.
    pub search: Option<(PlaceQuery, Lookup)>,
    /// The search being downloaded ([`PlaceQuery::key`]).
    loading: Option<String>,
    task: Option<gpui::Task<()>>,
    /// The place whose details are being downloaded.
    details_loading: Option<String>,
    details_task: Option<gpui::Task<()>>,
}

impl Launcher {
    fn maps_enabled(cx: &App) -> bool {
        cx.global::<AppState>().config.maps.enabled
    }

    pub(super) fn maps_has_key(cx: &App) -> bool {
        !cx.global::<AppState>().config.maps.geoapify_key.is_blank()
    }

    /// The place the query asks for: what follows the tag, or what
    /// follows a keyword. None under another tag.
    fn place_query(&self, cx: &App) -> Option<PlaceQuery> {
        if self.clipboard || self.quicklink.is_some() || self.translate.command.is_some() {
            return None;
        }
        if self.maps.tagged {
            return PlaceQuery::new(&self.query);
        }
        cx.global::<AppState>().engine.place_query(&self.query)
    }

    /// A place was asked for with a keyword (it is the top hit).
    pub(super) fn is_explicit_place(&self) -> bool {
        self.maps.search.is_some()
    }

    /// Reads the places asked for, downloading them on a background thread
    /// (after a short pause in typing) when missing or old, then the
    /// details and the map of the selected one.
    pub(super) fn update_places(&mut self, cx: &mut Context<'_, Self>) {
        let Some(query) = self.place_query(cx) else {
            self.maps.search = None;
            return;
        };
        let state = cx.global::<AppState>();
        let (lookup, needs_fetch) = state.maps.lookup(&query);
        let key = query.key();
        let loading = self.maps.loading.as_deref() == Some(key.as_str());
        if needs_fetch && !loading && Self::maps_has_key(cx) {
            let service = state.maps.clone();
            let http = state.http.clone();
            let api_key = state.config.maps.geoapify_key.expose().to_owned();
            self.maps.loading = Some(key.clone());
            // Open the connection during the pause in typing.
            let (warm_service, warm_http) = (service.clone(), http.clone());
            cx.background_executor()
                .spawn(async move { warm_service.warm_up(warm_http.as_ref()) })
                .detach();
            let wanted = query.clone();
            self.maps.task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEARCH_DEBOUNCE).await;
                let still_wanted = this
                    .update(cx, |this, _| {
                        this.maps
                            .search
                            .as_ref()
                            .is_some_and(|(q, _)| q.key() == wanted.key())
                    })
                    .unwrap_or(false);
                if still_wanted {
                    let query = wanted.clone();
                    cx.background_executor()
                        .spawn(async move { service.search(http.as_ref(), &api_key, &query) })
                        .await;
                }
                let _ = this.update(cx, |this, cx| {
                    if this.maps.loading.as_deref() == Some(wanted.key().as_str()) {
                        this.maps.task = None;
                        this.maps.loading = None;
                    }
                    if still_wanted {
                        this.refresh(cx);
                    }
                });
            }));
        }
        self.maps.search = Some((query, lookup));
        self.update_selected_place(cx);
    }

    /// The place of the selected row, once found.
    fn selected_place(&self) -> Option<&Place> {
        let item = self.items.get(self.selected)?;
        if item.kind != ItemKind::Place {
            return None;
        }
        let (_, lookup) = self.maps.search.as_ref()?;
        maps::place_of(lookup, &item.id)
    }

    /// Downloads the details of the selected place and draws its map.
    fn update_selected_place(&mut self, cx: &mut Context<'_, Self>) {
        let Some(place) = self.selected_place().cloned() else {
            return;
        };
        let state = cx.global::<AppState>();
        let api_key = state.config.maps.geoapify_key.expose().to_owned();
        let (_, needs_fetch) = state.maps.details_lookup(&place.id);
        let loading = self.maps.details_loading.as_deref() == Some(place.id.as_str());
        if needs_fetch && !loading {
            let service = state.maps.clone();
            let http = state.http.clone();
            let key = api_key.clone();
            let id = place.id.clone();
            self.maps.details_loading = Some(id.clone());
            self.maps.details_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(DETAILS_DEBOUNCE).await;
                let still_wanted = this
                    .update(cx, |this, _| {
                        this.selected_place().is_some_and(|p| p.id == id)
                    })
                    .unwrap_or(false);
                if still_wanted {
                    let id = id.clone();
                    cx.background_executor()
                        .spawn(async move { service.details(http.as_ref(), &key, &id) })
                        .await;
                }
                let _ = this.update(cx, |this, cx| {
                    if this.maps.details_loading.as_deref() == Some(id.as_str()) {
                        this.maps.details_loading = None;
                        this.maps.details_task = None;
                    }
                    cx.notify();
                });
            }));
        }
        request_map(&place, api_key, cx);
    }

    /// <kbd>Tab</kbd> on a map keyword (`mappa`, `mappa Colosseo`): the
    /// keyword becomes the tag and the place stays. Returns whether it did.
    pub(super) fn maps_tab(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if self.maps.tagged
            || self.quicklink.is_some()
            || self.translate.command.is_some()
            || self.is_folder_search()
            || !Self::maps_enabled(cx)
        {
            return false;
        }
        let Some(rest) = maps::split_keyword(&self.query) else {
            return false;
        };
        self.set_maps_tag(true, rest, cx);
        true
    }

    /// Sets or removes the tag; `text` becomes the query.
    fn set_maps_tag(&mut self, on: bool, text: String, cx: &mut Context<'_, Self>) {
        let placeholder: SharedString = if on {
            maps::text().placeholder.into()
        } else {
            i18n::t().placeholder.into()
        };
        self.maps = MapsState {
            tagged: on,
            ..MapsState::default()
        };
        self.selected = 0;
        if on {
            // Nothing of the ordinary search is kept under the tag.
            self.date = None;
            self.filter = None;
            self.folder = None;
            self.folder_name = None;
            self.typed_date = None;
            self.weather = None;
            self.wiki = None;
            self.dictionary = None;
            self.flight = None;
            self.stock = None;
        }
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, cx);
            input.set_suffix(None, cx);
            input.set_text_at_end(text.clone(), cx);
        });
        // Setting the same text again does not search: do it here.
        if self.query == text {
            self.set_query(text, cx);
        }
    }

    /// Removes the tag, keeping the text typed.
    pub(super) fn clear_maps_tag(&mut self, cx: &mut Context<'_, Self>) {
        if self.maps.tagged {
            let text = self.query.clone();
            self.set_maps_tag(false, text, cx);
        }
    }

    /// The rows while the tag is set: every place found for the query.
    pub(super) fn show_places(&mut self, cx: &mut Context<'_, Self>) {
        self.fast_items.clear();
        self.file_items.clear();
        self.content_items.clear();
        self.conversion = None;
        self.clocks.clear();
        self.input
            .update(cx, |input, cx| input.set_suffix(None, cx));
        let has_key = Self::maps_has_key(cx);
        let rows = match PlaceQuery::new(&self.query) {
            Some(query) => {
                let (lookup, _) = cx.global::<AppState>().maps.lookup(&query);
                maps::rows(&query, &lookup, has_key)
            }
            // Nothing typed yet: only the request for a key, if missing.
            None if !has_key => maps::rows(
                &PlaceQuery {
                    text: String::new(),
                },
                &Lookup::Pending,
                false,
            ),
            None => Vec::new(),
        };
        let selected_id = self.items.get(self.selected).map(|i| i.id.clone());
        self.sections = if rows.is_empty() {
            Vec::new()
        } else {
            vec![Section {
                title: maps::text().section,
                items: rows.clone(),
            }]
        };
        self.selected = selected_id
            .and_then(|id| rows.iter().position(|i| i.id == id))
            .unwrap_or(0);
        self.items = rows;
        self.update_places(cx);
        cx.notify();
    }

    /// `mappa` → `Tab: cerca nelle mappe` after the text.
    pub(super) fn maps_hint(&self, cx: &Context<'_, Self>) -> Option<SharedString> {
        if self.maps.tagged
            || self.quicklink.is_some()
            || self.translate.command.is_some()
            || self.is_folder_search()
            || !Self::maps_enabled(cx)
        {
            return None;
        }
        maps::split_keyword(&self.query)?;
        Some(maps::text().tab_hint.into())
    }

    /// The tag before the query; clicking it removes it.
    pub(super) fn render_maps_tag(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        self.maps.tagged.then(|| {
            tag("maps-tag", format!("📍 {}", maps::text().section))
                .on_click(cx.listener(|this, _, _, cx| this.clear_maps_tag(cx)))
                .into_any_element()
        })
    }

    /// The side panel of a place row: the place, or what is going on.
    pub(super) fn render_place_panel(&self, item: &SearchItem, cx: &App) -> AnyElement {
        if let Some(place) = self.selected_place() {
            let details = cx.global::<AppState>().maps.details_lookup(&place.id).0;
            return render_place(place, &details, cx);
        }
        render_status(item)
    }
}

/// The key of a place's map in the preview cache.
fn map_source(place: &Place, style: Style, zoom: u8) -> String {
    format!(
        "map:{}:{zoom}:{:.6},{:.6}",
        style.name(),
        place.lat,
        place.lon
    )
}

fn current_style() -> Style {
    if theme::is_light() {
        Style::Light
    } else {
        Style::Dark
    }
}

fn zoom_of(place: &Place) -> u8 {
    tiles::zoom_for(place, f64::from(MAP_WIDTH), f64::from(MAP_HEIGHT))
}

/// Draws the map of `place` into the preview cache, unless it is there.
fn request_map(place: &Place, api_key: String, cx: &mut App) {
    let style = current_style();
    let zoom = zoom_of(place);
    let source = map_source(place, style, zoom);
    if icons::has_preview(&source, cx) {
        return;
    }
    let state = cx.global::<AppState>();
    let cache = state.tiles.clone();
    let http = state.http.clone();
    let (lat, lon) = (place.lat, place.lon);
    icons::request_rgba(
        source,
        move || compose(&cache, http.as_ref(), &api_key, style, lat, lon, zoom),
        cx,
    );
}

/// The map centred on `lat`, `lon`: its tiles (downloaded in parallel)
/// stitched into one `@2x` picture. `None` when no tile could be had.
fn compose(
    cache: &TileCache,
    http: &dyn HttpClient,
    api_key: &str,
    style: Style,
    lat: f64,
    lon: f64,
    zoom: u8,
) -> Option<RgbaImage> {
    let placements = tiles::view(lat, lon, zoom, f64::from(MAP_WIDTH), f64::from(MAP_HEIGHT));
    let decoded: Vec<_> = std::thread::scope(|scope| {
        let handles: Vec<_> = placements
            .iter()
            .map(|p| {
                scope.spawn(move || {
                    let bytes = cache
                        .get(http, style, p.tile, api_key)
                        .inspect_err(|err| log::debug!("map tile: {err}"))
                        .ok()?;
                    let tile = image::load_from_memory(&bytes).ok()?.into_rgba8();
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a tile's edge in pixels"
                    )]
                    let edge = (tiles::TILE_SIZE * MAP_SCALE) as u32;
                    let tile = if tile.width() == edge {
                        tile
                    } else {
                        image::imageops::resize(
                            &tile,
                            edge,
                            edge,
                            image::imageops::FilterType::Triangle,
                        )
                    };
                    Some((*p, tile))
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok().flatten())
            .collect()
    });
    if decoded.is_empty() {
        return None;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the map's size in pixels"
    )]
    let mut map = RgbaImage::new(
        (f64::from(MAP_WIDTH) * MAP_SCALE) as u32,
        (f64::from(MAP_HEIGHT) * MAP_SCALE) as u32,
    );
    for (p, tile) in decoded {
        #[allow(clippy::cast_possible_truncation, reason = "pixels")]
        image::imageops::overlay(
            &mut map,
            &tile,
            (p.left * MAP_SCALE).round() as i64,
            (p.top * MAP_SCALE).round() as i64,
        );
    }
    Some(map)
}

/// The panel while the place is not known: being looked for, not found,
/// failed, or no key.
fn render_status(item: &SearchItem) -> AnyElement {
    let glyph =
        if item.action == lumen_core::Action::System(lumen_core::SystemCommand::LumenSettings) {
            "🔑"
        } else {
            "📍"
        };
    div()
        .w(px(theme::DETAIL_WIDTH))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(theme::divider())
        .flex()
        .flex_col()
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
                .child(item.title.clone()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .text_center()
                .line_clamp(3)
                .child(item.subtitle.clone()),
        )
        .into_any_element()
}

#[allow(clippy::too_many_lines, reason = "one panel, top to bottom")]
fn render_place(place: &Place, details: &DetailsLookup, cx: &App) -> AnyElement {
    let t = maps::text();
    let details: Option<&Details> = match details {
        DetailsLookup::Ready(details) => Some(details.as_ref()),
        _ => None,
    };
    let category = details
        .and_then(|d| maps::Category::of_categories(d.categories.iter().map(String::as_str)))
        .unwrap_or(place.category);
    let mut rows: Vec<AnyElement> = Vec::new();
    if let Some(phone) = details.and_then(|d| d.phone.clone()) {
        let copied = phone.clone();
        rows.push(
            info_row(
                "place-phone",
                t.phone,
                value_text(phone).text_color(theme::accent()),
            )
            .cursor_pointer()
            .hover(|d| d.bg(theme::hover()))
            .on_click(move |_, _, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
            })
            .into_any_element(),
        );
    }
    if let Some(website) = details.and_then(|d| d.website.clone()) {
        let shown = website
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("www.")
            .trim_end_matches('/')
            .to_owned();
        rows.push(
            info_row(
                "place-website",
                t.website,
                value_text(shown).truncate().text_color(theme::accent()),
            )
            .cursor_pointer()
            .hover(|d| d.bg(theme::hover()))
            .on_click(move |_, _, cx: &mut App| cx.open_url(&website))
            .into_any_element(),
        );
    }
    if !place.address.is_empty() {
        rows.push(
            info_row(
                "place-address",
                t.address,
                lines(address_lines(&place.address)),
            )
            .into_any_element(),
        );
    }
    rows.push(
        info_row("place-category", t.category, value_text(category.label())).into_any_element(),
    );
    if let Some(hours) = details.and_then(|d| d.opening_hours.clone()) {
        let hours = hours
            .split(';')
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .map(str::to_owned)
            .collect();
        rows.push(info_row("place-hours", t.hours, lines(hours)).into_any_element());
    }
    let rule = || div().h(px(1.)).flex_none().bg(theme::divider());
    div()
        .w(px(theme::DETAIL_WIDTH))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(theme::divider())
        .flex()
        .flex_col()
        .child(render_map(place, cx))
        .child(
            div()
                .id("place-info")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px_4()
                .pt_3()
                .pb_2()
                .flex()
                .flex_col()
                .child(
                    div()
                        // Not squeezed when the details are long: they scroll.
                        .flex_none()
                        .px_1()
                        .pb_2()
                        .text_size(px(20.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_center()
                        .line_clamp(2)
                        .child(place.name.clone()),
                )
                .child(rule())
                .child(div().flex_none().pt_1().flex().flex_col().children(rows)),
        )
        .child(rule())
        .child(
            div()
                .px_4()
                .py_2()
                .flex()
                .gap_2()
                .child(button(
                    "directions-to",
                    t.directions_to,
                    place.directions_to_url(),
                ))
                .child(button(
                    "directions-from",
                    t.directions_from,
                    place.directions_from_url(),
                )),
        )
        .into_any_element()
}

/// The map with the pin on the place and the mandatory credit; the
/// window's background until the tiles are there.
fn render_map(place: &Place, cx: &App) -> impl IntoElement + use<> {
    let source = map_source(place, current_style(), zoom_of(place));
    let picture = cx.global::<AppState>().images.previews.get(&source);
    div()
        .relative()
        .w(px(MAP_WIDTH))
        .h(px(MAP_HEIGHT))
        .flex_none()
        .overflow_hidden()
        .bg(theme::icon_background())
        .children(picture.map(|picture| {
            img(picture)
                .absolute()
                .top_0()
                .left_0()
                .w(px(MAP_WIDTH))
                .h(px(MAP_HEIGHT))
        }))
        .child(
            canvas(|_, _, _| (), paint_pin)
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .right_0()
                .px_1()
                .rounded_tl_sm()
                .bg(if theme::is_light() {
                    rgba(0xffff_ffb0)
                } else {
                    rgba(0x0000_0090)
                })
                .text_size(px(9.))
                .text_color(theme::muted())
                .child("© OpenStreetMap contributors · Geoapify"),
        )
}

/// A pin like Spotlight's, its tip on the middle of the map (the place).
fn paint_pin(bounds: Bounds<gpui::Pixels>, (): (), window: &mut Window, _: &mut App) {
    let origin = bounds.origin;
    let (cx, cy) = (MAP_WIDTH / 2.0, MAP_HEIGHT / 2.0);
    let at = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
    let circle = |x: f32, y: f32, r: f32, color| {
        gpui::fill(
            Bounds::new(at(x - r, y - r), size(px(2. * r), px(2. * r))),
            color,
        )
        .corner_radii(px(r))
    };
    let triangle = |half: f32, top: f32, tip: f32| {
        let mut path = PathBuilder::fill();
        path.move_to(at(cx - half, cy - top));
        path.line_to(at(cx + half, cy - top));
        path.line_to(at(cx, cy - tip));
        path.close();
        path.build().ok()
    };
    let head = cy - 20.0;
    // A soft shadow on the ground, then the white outline, then the pin.
    window.paint_quad(
        gpui::fill(
            Bounds::new(at(cx - 6., cy - 2.), size(px(12.), px(4.))),
            rgba(0x0000_0040),
        )
        .corner_radii(px(2.)),
    );
    if let Some(path) = triangle(8.5, 22.0, -1.5) {
        window.paint_path(path, rgb(0x00ff_ffff));
    }
    window.paint_quad(circle(cx, head, 12.5, rgb(0x00ff_ffff)));
    if let Some(path) = triangle(7.0, 22.0, 0.5) {
        window.paint_path(path, rgb(PIN));
    }
    window.paint_quad(circle(cx, head, 10.5, rgb(PIN)));
    window.paint_quad(circle(cx, head, 3.5, rgb(0x00ff_ffff)));
}

/// "Piazza del Colosseo, 1, 00184 Roma RM, Italia" on lines as on an
/// envelope: a house number stays with its street.
fn address_lines(address: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for part in address.split(", ").map(str::trim).filter(|p| !p.is_empty()) {
        let number = part.len() <= 6 && part.starts_with(|c: char| c.is_ascii_digit());
        match lines.last_mut() {
            Some(last) if number && !last.ends_with(|c: char| c.is_ascii_digit()) => {
                last.push_str(", ");
                last.push_str(part);
            }
            _ => lines.push(part.to_owned()),
        }
    }
    lines
}

fn value_text(text: impl Into<SharedString>) -> gpui::Div {
    div().text_size(px(13.)).child(text.into())
}

fn lines(lines: Vec<String>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .children(lines.into_iter().map(|l| div().text_size(px(13.)).child(l)))
}

/// A label on the left, the value on the right.
fn info_row(
    id: &'static str,
    label: &'static str,
    value: impl IntoElement,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_1()
        .py_1()
        .rounded_md()
        .flex()
        .items_start()
        .gap_3()
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .flex_none()
                .text_size(px(12.))
                .text_color(theme::muted())
                .pt(px(1.))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(value))
}

fn button(id: &'static str, label: &'static str, url: String) -> impl IntoElement {
    let url = Arc::<str>::from(url);
    div()
        .id(id)
        .flex_1()
        .h(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .bg(theme::icon_background())
        .hover(|d| d.bg(theme::hover()))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(label)
        .on_click(move |_, _, cx: &mut App| cx.open_url(&url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_on_lines() {
        assert_eq!(
            address_lines("Piazza del Colosseo, 1, 00184 Roma RM, Italia"),
            ["Piazza del Colosseo, 1", "00184 Roma RM", "Italia"]
        );
        assert_eq!(
            address_lines("Orlando, FL 32830, United States of America"),
            ["Orlando", "FL 32830", "United States of America"]
        );
    }
}
