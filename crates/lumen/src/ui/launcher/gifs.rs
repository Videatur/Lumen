//! The GIF grid (`gifs` + <kbd>Tab</kbd>, or Enter on `gifs gatti`), like
//! Raycast: one grid across the window instead of the list and its panel.
//! The arrows move in the grid, <kbd>Enter</kbd> pastes the selected GIF
//! where the user was, <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it.
//!
//! Memory: GPUI keeps every frame of an animation decoded (and uploaded to
//! the GPU), about 5 MB for a small GIF. So the grid shows each GIF's first
//! frame (a few dozen KB) and only one moves, the GIF under the mouse or
//! else the selected one; the pictures
//! are freed when the search changes and when the window closes.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{
    AnyElement, App, Context, ObjectFit, RenderImage, ScrollHandle, SharedString, StyledImage,
    Task, Window, div, img, prelude::*, px,
};
use image::Frame;
use lumen_core::gifs::{self, Failure, Gif, GifQuery};
use lumen_core::i18n;
use lumen_core::platform::HttpClient;

use super::{Launcher, Secondary, split_footer, tag, theme};
use crate::state::AppState;

/// Pause in typing before GIPHY is asked: every request counts against
/// the beta key's 100 an hour.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(450);
/// Pause before a GIF's animation is downloaded, so moving
/// through the grid does not download each one.
const ANIMATION_DEBOUNCE: Duration = Duration::from_millis(150);
/// GIFs in a row of the grid.
pub(super) const COLUMNS: usize = 4;
const GRID_PADDING: f32 = 12.;
const GAP: f32 = 8.;
const CELL_HEIGHT: f32 = 124.;
const HEADER_HEIGHT: f32 = theme::SECTION_HEADER_HEIGHT;
/// Frames of an animation decoded at most, whatever their size...
const MAX_FRAMES: usize = 150;
/// ...and at most this many bytes of them (BGRA): the rest of a long GIF
/// is not played.
const MAX_ANIMATION_BYTES: usize = 24 << 20;
/// Copied GIFs older than this are deleted from the temporary folder.
const KEEP_COPIES: Duration = Duration::from_hours(24);

/// What the grid knows about its search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Loading,
    Ready,
    Failed(Failure),
    NoKey,
}

/// The GIF tag, the GIFs found and their pictures.
pub(super) struct GifState {
    /// The tag (`gifs` + Tab): the query is searched on GIPHY.
    pub tagged: bool,
    /// The search shown ([`GifQuery::key`]).
    shown: Option<String>,
    status: Status,
    gifs: Vec<Gif>,
    next_offset: Option<usize>,
    loading_more: bool,
    selected: usize,
    /// Bumped by every new search: late answers to older ones are dropped.
    generation: u64,
    task: Option<Task<()>>,
    more_task: Option<Task<()>>,
    /// First frames, by GIF id.
    stills: HashMap<String, Arc<RenderImage>>,
    stills_loading: HashSet<String>,
    /// The id of the GIF under the mouse: it plays instead of the selected
    /// one.
    hovered: Option<String>,
    /// The animation of the GIF playing ([`GifState::playing`]).
    animated: Option<(String, Arc<RenderImage>)>,
    animated_task: Option<Task<()>>,
    scroll: ScrollHandle,
}

impl Default for GifState {
    fn default() -> Self {
        Self {
            tagged: false,
            shown: None,
            status: Status::Loading,
            gifs: Vec::new(),
            next_offset: None,
            loading_more: false,
            selected: 0,
            generation: 0,
            task: None,
            more_task: None,
            stills: HashMap::new(),
            stills_loading: HashSet::new(),
            hovered: None,
            animated: None,
            animated_task: None,
            scroll: ScrollHandle::new(),
        }
    }
}

impl GifState {
    /// The GIF that moves: the one under the mouse, else the selected one.
    fn playing(&self) -> Option<&Gif> {
        self.hovered
            .as_ref()
            .and_then(|id| self.gifs.iter().find(|g| g.id == *id))
            .or_else(|| self.gifs.get(self.selected))
    }

    /// Frees every picture (here and on the GPU).
    fn drop_pictures(&mut self, cx: &mut App) {
        for (_, image) in self.stills.drain() {
            cx.drop_image(image, None);
        }
        self.stills_loading.clear();
        if let Some((_, image)) = self.animated.take() {
            cx.drop_image(image, None);
        }
        self.animated_task = None;
        self.hovered = None;
    }
}

impl Launcher {
    fn gifs_enabled(cx: &App) -> bool {
        cx.global::<AppState>().config.gifs.enabled
    }

    fn gifs_have_key(cx: &App) -> bool {
        !cx.global::<AppState>().config.gifs.giphy_key.is_blank()
    }

    fn other_tag_set(&self) -> bool {
        self.clipboard
            || self.quicklink.is_some()
            || self.translate.command.is_some()
            || self.maps.tagged
            || self.emoji.tagged
    }

    /// <kbd>Tab</kbd> on a GIF keyword (`gifs`, `gifs gatti`): the keyword
    /// becomes the tag and the words stay. Returns whether it did.
    pub(super) fn gifs_tab(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if self.gifs.tagged
            || self.other_tag_set()
            || self.is_folder_search()
            || !Self::gifs_enabled(cx)
        {
            return false;
        }
        let Some(rest) = gifs::split_keyword(&self.query) else {
            return false;
        };
        self.set_gifs_tag(true, rest, cx);
        true
    }

    /// <kbd>Enter</kbd> on the row of `gifs gatti`: the grid of `text`.
    pub(super) fn open_gifs(&mut self, text: String, cx: &mut Context<'_, Self>) {
        self.set_gifs_tag(true, text, cx);
    }

    /// Sets or removes the tag; `text` becomes the query.
    fn set_gifs_tag(&mut self, on: bool, text: String, cx: &mut Context<'_, Self>) {
        let placeholder: SharedString = if on {
            gifs::text().placeholder.into()
        } else {
            i18n::t().placeholder.into()
        };
        self.gifs.drop_pictures(cx);
        self.gifs = GifState {
            tagged: on,
            ..GifState::default()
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
            self.items.clear();
            self.sections.clear();
        }
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, cx);
            input.set_suffix(None, cx);
            input.set_arrows_to_parent(on);
            input.set_text_at_end(text.clone(), cx);
        });
        // Setting the same text again does not search: do it here.
        if self.query == text {
            self.set_query(text, cx);
        }
    }

    /// Removes the tag, keeping the text typed.
    pub(super) fn clear_gifs_tag(&mut self, cx: &mut Context<'_, Self>) {
        if self.gifs.tagged {
            let text = self.query.clone();
            self.set_gifs_tag(false, text, cx);
        }
    }

    /// `gifs` → `Tab: cerca GIF` after the text.
    pub(super) fn gifs_hint(&self, cx: &Context<'_, Self>) -> Option<SharedString> {
        if self.gifs.tagged
            || self.other_tag_set()
            || self.is_folder_search()
            || !Self::gifs_enabled(cx)
        {
            return None;
        }
        gifs::split_keyword(&self.query)?;
        Some(gifs::text().tab_hint.into())
    }

    /// The tag before the query; clicking it removes it.
    pub(super) fn render_gifs_tag(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        self.gifs.tagged.then(|| {
            tag("gifs-tag", format!("🎞️ {}", gifs::SECTION))
                .on_click(cx.listener(|this, _, _, cx| this.clear_gifs_tag(cx)))
                .into_any_element()
        })
    }

    /// Searches the query on GIPHY (its trending GIFs when empty), after a
    /// pause in typing; nothing when it is already shown.
    pub(super) fn search_gifs(&mut self, cx: &mut Context<'_, Self>) {
        self.fast_items.clear();
        self.file_items.clear();
        self.content_items.clear();
        self.conversion = None;
        self.clocks.clear();
        self.items.clear();
        self.sections.clear();
        self.input
            .update(cx, |input, cx| input.set_suffix(None, cx));
        let query = GifQuery::new(&self.query);
        let key = query.key();
        let failed = matches!(self.gifs.status, Status::Failed(_));
        if self.gifs.shown.as_deref() == Some(key.as_str()) && !failed {
            cx.notify();
            return;
        }
        self.gifs.drop_pictures(cx);
        self.gifs.shown = Some(key);
        self.gifs.gifs.clear();
        self.gifs.selected = 0;
        self.gifs.next_offset = None;
        self.gifs.loading_more = false;
        self.gifs.more_task = None;
        self.gifs.generation += 1;
        self.gifs.scroll.set_offset(gpui::point(px(0.), px(0.)));
        if !Self::gifs_have_key(cx) {
            self.gifs.status = Status::NoKey;
            self.gifs.task = None;
            cx.notify();
            return;
        }
        self.gifs.status = Status::Loading;
        let generation = self.gifs.generation;
        let state = cx.global::<AppState>();
        let (service, http) = (state.gifs.clone(), state.http.clone());
        let api_key = state.config.gifs.giphy_key.expose().to_owned();
        {
            let (service, http) = (service.clone(), http.clone());
            cx.background_executor()
                .spawn(async move { service.warm_up(http.as_ref()) })
                .detach();
        }
        // Trending: nothing being typed, no reason to wait.
        let pause = if query.is_trending() {
            Duration::ZERO
        } else {
            SEARCH_DEBOUNCE
        };
        self.gifs.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(pause).await;
            let current = this
                .update(cx, |this, _| this.gifs.generation == generation)
                .unwrap_or(false);
            if !current {
                return;
            }
            let page = cx
                .background_executor()
                .spawn(async move { service.fetch(http.as_ref(), &api_key, &query, 0) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.gifs.generation != generation {
                    return;
                }
                this.gifs.task = None;
                match page {
                    Ok(page) => {
                        this.gifs.gifs = page.gifs;
                        this.gifs.next_offset = page.next_offset;
                        this.gifs.status = Status::Ready;
                        this.request_stills(cx);
                        this.request_animation(cx);
                    }
                    Err(failure) => this.gifs.status = Status::Failed(failure),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Asks for the next page once the selection reaches the last row.
    fn load_more_gifs(&mut self, cx: &mut Context<'_, Self>) {
        let Some(offset) = self.gifs.next_offset else {
            return;
        };
        let last_row = self.gifs.gifs.len().saturating_sub(1) / COLUMNS;
        if self.gifs.loading_more || self.gifs.selected / COLUMNS < last_row {
            return;
        }
        self.gifs.loading_more = true;
        let generation = self.gifs.generation;
        let state = cx.global::<AppState>();
        let (service, http) = (state.gifs.clone(), state.http.clone());
        let api_key = state.config.gifs.giphy_key.expose().to_owned();
        let query = GifQuery::new(self.gifs.shown.as_deref().unwrap_or_default());
        self.gifs.more_task = Some(cx.spawn(async move |this, cx| {
            let page = cx
                .background_executor()
                .spawn(async move { service.fetch(http.as_ref(), &api_key, &query, offset) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.gifs.generation != generation {
                    return;
                }
                this.gifs.loading_more = false;
                this.gifs.more_task = None;
                // A failure only stops the scrolling: what is shown stays.
                let Ok(page) = page else {
                    this.gifs.next_offset = None;
                    return;
                };
                let known: HashSet<String> = this.gifs.gifs.iter().map(|g| g.id.clone()).collect();
                this.gifs
                    .gifs
                    .extend(page.gifs.into_iter().filter(|g| !known.contains(&g.id)));
                this.gifs.gifs.truncate(gifs::MAX_GIFS);
                this.gifs.next_offset = page.next_offset;
                this.request_stills(cx);
                cx.notify();
            });
        }));
    }

    /// Downloads the first frames not loaded yet, each on its own
    /// background task.
    fn request_stills(&mut self, cx: &mut Context<'_, Self>) {
        let http = cx.global::<AppState>().http.clone();
        let generation = self.gifs.generation;
        let missing: Vec<(String, String)> = self
            .gifs
            .gifs
            .iter()
            .filter(|g| {
                !self.gifs.stills.contains_key(&g.id) && !self.gifs.stills_loading.contains(&g.id)
            })
            .map(|g| (g.id.clone(), g.still.url.clone()))
            .collect();
        for (id, url) in missing {
            self.gifs.stills_loading.insert(id.clone());
            let http = http.clone();
            cx.spawn(async move |this, cx| {
                let image = cx
                    .background_executor()
                    .spawn(async move { download(http.as_ref(), &url, decode_still) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    let Some(image) = image else {
                        return;
                    };
                    let wanted =
                        this.gifs.generation == generation && this.gifs.stills_loading.remove(&id);
                    if wanted {
                        this.gifs.stills.insert(id, image);
                        cx.notify();
                    } else {
                        cx.drop_image(image, None);
                    }
                });
            })
            .detach();
        }
    }

    /// Downloads the animation of the GIF to play, after a short pause, and
    /// frees the previous one.
    fn request_animation(&mut self, cx: &mut Context<'_, Self>) {
        let Some(gif) = self.gifs.playing() else {
            return;
        };
        let (id, url) = (gif.id.clone(), gif.animated.url.clone());
        if self
            .gifs
            .animated
            .as_ref()
            .is_some_and(|(playing, _)| *playing == id)
        {
            return;
        }
        if let Some((_, image)) = self.gifs.animated.take() {
            cx.drop_image(image, None);
        }
        if cx.reduce_motion() {
            return;
        }
        let http = cx.global::<AppState>().http.clone();
        self.gifs.animated_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ANIMATION_DEBOUNCE).await;
            let still_playing = |this: &Launcher| this.gifs.playing().is_some_and(|g| g.id == id);
            if !this
                .update(cx, |this, _| still_playing(this))
                .unwrap_or(false)
            {
                return;
            }
            let image = cx
                .background_executor()
                .spawn(async move { download(http.as_ref(), &url, decode_animation) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(image) = image else {
                    return;
                };
                if still_playing(this) {
                    let id = id.clone();
                    if let Some((_, old)) = this.gifs.animated.replace((id, image)) {
                        cx.drop_image(old, None);
                    }
                    cx.notify();
                } else {
                    cx.drop_image(image, None);
                }
            });
        }));
    }

    /// The mouse entered or left the GIF `id`: it plays while it is there.
    fn hover_gif(&mut self, id: &str, hovered: bool, cx: &mut Context<'_, Self>) {
        if hovered {
            self.gifs.hovered = Some(id.to_owned());
        } else if self.gifs.hovered.as_deref() == Some(id) {
            self.gifs.hovered = None;
        } else {
            // Already on another GIF.
            return;
        }
        self.request_animation(cx);
        cx.notify();
    }

    /// Moves the selection by `delta` cells (±1 sideways, ±[`COLUMNS`] up
    /// and down), staying in the grid.
    pub(super) fn move_in_grid(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        let len = self.gifs.gifs.len();
        if len == 0 {
            return;
        }
        let Some(target) = self.gifs.selected.checked_add_signed(delta) else {
            return;
        };
        let target = if target >= len {
            // Down from a row above the last, incomplete one: its last GIF.
            if delta > 1 && self.gifs.selected / COLUMNS < (len - 1) / COLUMNS {
                len - 1
            } else {
                return;
            }
        } else {
            target
        };
        self.gifs.selected = target;
        // The header is the first child of the grid.
        self.gifs.scroll.scroll_to_item(1 + target / COLUMNS);
        self.request_animation(cx);
        self.load_more_gifs(cx);
        cx.notify();
    }

    /// <kbd>Enter</kbd> (paste) or <kbd>Ctrl</kbd>+<kbd>Enter</kbd> (copy)
    /// in the grid; without a key, Enter opens its option.
    pub(super) fn gifs_confirm(
        &mut self,
        paste: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.gifs.status == Status::NoKey {
            self.open_settings_at(lumen_core::settings::Group::Gifs, window, cx);
            return;
        }
        let Some(gif) = self.gifs.gifs.get(self.gifs.selected).cloned() else {
            return;
        };
        let state = cx.global::<AppState>();
        let http = state.http.clone();
        let target = paste.then_some(state.clipboard.target).flatten();
        window.remove_window();
        cx.background_executor()
            .spawn(async move { put_on_clipboard(http.as_ref(), &gif, target) })
            .detach();
    }

    /// The window's height while the grid is shown: as tall as it gets.
    pub(super) fn gifs_height() -> f32 {
        theme::INPUT_HEIGHT + 1. + theme::MAX_LIST_HEIGHT + theme::FOOTER_HEIGHT
    }

    /// The footer of the grid: the arrows, Esc and GIPHY's attribution on
    /// the left, paste and copy on the right.
    pub(super) fn gifs_footer(&self) -> (SharedString, SharedString, Option<SharedString>) {
        let t = gifs::text();
        let (keys, actions) =
            split_footer(i18n::t().footer, Some(t.paste), Secondary::Label(t.copy));
        let esc = keys.rsplit(" · ").next().unwrap_or_default();
        let keys = format!("{} · {esc}", t.navigate);
        let actions = if self.gifs.gifs.is_empty() {
            String::new()
        } else {
            actions
        };
        (keys.into(), actions.into(), Some(gifs::ATTRIBUTION.into()))
    }

    /// The grid, or what is going on.
    pub(super) fn render_gif_grid(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let t = gifs::text();
        let message = match self.gifs.status {
            Status::NoKey => Some((t.no_key, Some(t.no_key_detail))),
            Status::Failed(failure) => Some((failure.message(), None)),
            Status::Loading => Some((t.loading, None)),
            Status::Ready if self.gifs.gifs.is_empty() => Some((t.not_found, None)),
            Status::Ready => None,
        };
        if let Some((title, detail)) = message {
            return div()
                .flex_1()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_1()
                .child(div().text_size(px(15.)).child(title))
                .when_some(detail, |d, detail| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(detail),
                    )
                })
                .into_any_element();
        }
        let heading = if self.query.trim().is_empty() {
            t.trending
        } else {
            gifs::SECTION
        };
        let header = div()
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .px(px(GRID_PADDING))
            .flex()
            .items_end()
            .pb_1()
            .text_size(px(11.))
            .text_color(theme::muted())
            .child(heading)
            .into_any_element();
        let rows = self
            .gifs
            .gifs
            .chunks(COLUMNS)
            .enumerate()
            .map(|(row, gifs)| {
                div()
                    .flex_none()
                    .flex()
                    .gap(px(GAP))
                    .px(px(GRID_PADDING))
                    .pb(px(GAP))
                    .children(
                        gifs.iter()
                            .enumerate()
                            .map(|(column, gif)| self.render_cell(row * COLUMNS + column, gif, cx)),
                    )
                    .into_any_element()
            });
        div()
            .id("gif-grid")
            .flex_1()
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.gifs.scroll)
            .child(header)
            .children(rows)
            .into_any_element()
    }

    fn render_cell(&self, index: usize, gif: &Gif, cx: &mut Context<'_, Self>) -> AnyElement {
        let selected = index == self.gifs.selected;
        let animation = self
            .gifs
            .animated
            .as_ref()
            .filter(|(id, _)| *id == gif.id)
            .map(|(_, image)| image.clone());
        let fit = |picture| {
            img(picture)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded_md()
        };
        // GPUI only plays the pictures that have an id.
        let picture = match animation {
            Some(image) => Some(
                fit(image)
                    .id(SharedString::from(format!("gif-animation:{}", gif.id)))
                    .into_any_element(),
            ),
            None => self
                .gifs
                .stills
                .get(&gif.id)
                .map(|image| fit(image.clone()).into_any_element()),
        };
        let id = gif.id.clone();
        #[allow(clippy::cast_precision_loss, reason = "four columns")]
        let width = (theme::WINDOW_WIDTH - 2. * GRID_PADDING - GAP * (COLUMNS as f32 - 1.))
            / COLUMNS as f32;
        div()
            .id(SharedString::from(format!("gif:{}", gif.id)))
            .w(px(width))
            .h(px(CELL_HEIGHT))
            .flex_none()
            .rounded_lg()
            .overflow_hidden()
            .bg(theme::hover())
            .border_2()
            .border_color(if selected {
                theme::text()
            } else {
                gpui::rgba(0)
            })
            .cursor_pointer()
            .children(picture)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.hover_gif(&id, *hovered, cx);
            }))
            // A click selects; a click on the selected GIF pastes it.
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.gifs.selected == index {
                    this.gifs_confirm(true, window, cx);
                } else {
                    let delta = index.cast_signed() - this.gifs.selected.cast_signed();
                    this.move_in_grid(delta, cx);
                }
            }))
            .into_any_element()
    }
}

/// Downloads `url` and decodes it with `decode`. Blocks.
fn download(
    http: &dyn HttpClient,
    url: &str,
    decode: fn(&[u8]) -> Option<Arc<RenderImage>>,
) -> Option<Arc<RenderImage>> {
    match http.get(url) {
        Ok(bytes) => decode(&bytes),
        Err(err) => {
            log::debug!("GIF picture not downloaded: {err}");
            None
        }
    }
}

/// The first frame of a GIF (or any picture), in GPUI's BGRA.
fn decode_still(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut image = image::load_from_memory(bytes).ok()?.into_rgba8();
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}

/// The frames of an animated GIF or WebP, in GPUI's BGRA, at most
/// [`MAX_FRAMES`] and [`MAX_ANIMATION_BYTES`] of them.
fn decode_animation(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let cursor = std::io::Cursor::new(bytes);
    let frames = if bytes.starts_with(b"GIF8") {
        collect_frames(image::codecs::gif::GifDecoder::new(cursor).ok()?)
    } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        let mut decoder = image::codecs::webp::WebPDecoder::new(cursor).ok()?;
        if !decoder.has_animation() {
            return decode_still(bytes);
        }
        let _ = decoder.set_background_color(image::Rgba([0, 0, 0, 0]));
        collect_frames(decoder)
    } else {
        return decode_still(bytes);
    };
    (!frames.is_empty()).then(|| Arc::new(RenderImage::new(frames)))
}

fn collect_frames<'a>(decoder: impl image::AnimationDecoder<'a>) -> Vec<Frame> {
    let mut frames = Vec::new();
    let mut total = 0;
    for frame in decoder.into_frames().take(MAX_FRAMES) {
        let Ok(mut frame) = frame else {
            break;
        };
        total += frame.buffer().as_raw().len();
        if total > MAX_ANIMATION_BYTES && !frames.is_empty() {
            break;
        }
        for pixel in frame.buffer_mut().pixels_mut() {
            pixel.0.swap(0, 2);
        }
        frames.push(frame);
    }
    frames
}

/// Downloads the GIF, saves it in the temporary folder and puts it on the
/// clipboard, then pastes it into `target` when given. Blocks.
fn put_on_clipboard(http: &dyn HttpClient, gif: &Gif, target: Option<isize>) {
    let Some(dir) = copies_dir() else {
        return;
    };
    let path = dir.join(gif.file_name());
    let saved = http
        .get(&gif.copy.url)
        .map_err(|err| err.to_string())
        .and_then(|bytes| std::fs::write(&path, bytes).map_err(|err| err.to_string()));
    if let Err(err) = saved {
        log::warn!("GIF not copied: {err}");
        return;
    }
    let html = gifs::html_clipboard(&gif.copy.url, &gif.title);
    if let Err(err) = lumen_windows::write_gif(&path.to_string_lossy(), &gif.copy.url, &html) {
        log::warn!("GIF not put on the clipboard: {err}");
        return;
    }
    log::info!("GIF copied: {}", path.display());
    if let Some(target) = target {
        let pasted = lumen_windows::paste_into(target);
        if pasted != lumen_windows::Pasted::Yes {
            log::info!("GIF copied, not pasted: {pasted:?}");
        }
    }
}

/// `%TEMP%\Lumen\GIF`, emptied of the copies older than a day.
fn copies_dir() -> Option<PathBuf> {
    let dir = std::env::temp_dir().join("Lumen").join("GIF");
    if let Err(err) = std::fs::create_dir_all(&dir) {
        log::warn!("cannot create {}: {err}", dir.display());
        return None;
    }
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let now = SystemTime::now();
        for entry in entries.flatten() {
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|modified| now.duration_since(modified).ok())
                .is_some_and(|age| age > KEEP_COPIES);
            if old {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    Some(dir)
}
