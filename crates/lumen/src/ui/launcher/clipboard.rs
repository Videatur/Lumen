//! The clipboard history in the launcher, like Spotlight's: the entries
//! by day (newest first) on the left, the selected one in full on the
//! right. <kbd>Enter</kbd> pastes it into the window that was active,
//! <kbd>Ctrl</kbd>+<kbd>Enter</kbd> only copies it,
//! <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd> deletes it,
//! <kbd>Ctrl</kbd>+<kbd>.</kbd> pins it (pinned entries come first and never
//! expire), <kbd>Ctrl</kbd>+<kbd>P</kbd> shows one kind of entry only.

use gpui::{
    AnyElement, App, ClipboardItem, Context, Focusable as _, FontWeight, IntoElement,
    ParentElement as _, SharedString, Styled as _, StyledImage as _, Window, div, img,
    prelude::FluentBuilder as _, px,
};
use jiff::tz::TimeZone;
use lumen_core::clipboard::{self, Clip, ClipKind, Day, KindFilter};
use lumen_core::sections::Section;
use lumen_core::{Action, ClipboardCommand, ItemKind, SearchItem, i18n, preview};

use super::Launcher;
use crate::icons;
use crate::state::{self, AppState};
use crate::ui::text_input::TextInput;
use crate::ui::theme;

/// The row shown while the history has nothing (or nothing matching).
pub(super) const EMPTY_ID: &str = "clip:empty";
/// Lines of an entry shown at most in its preview.
const PREVIEW_LINES: usize = 18;
/// Characters of an entry shown at most in its preview.
const PREVIEW_CHARS: usize = 3000;
/// Prefix of the image cache keys of the history's pictures.
const IMAGE_PREFIX: &str = "clipimg:";
/// Height of a line of the facts under the entry.
const FACT_HEIGHT: f32 = 30.;

impl Launcher {
    pub fn is_in_clipboard(&self) -> bool {
        self.clipboard
    }

    /// Shows the history instead of the search results, with an empty
    /// query (any tag is removed).
    pub fn open_clipboard(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.is_in_settings() {
            self.settings = None;
        }
        if self.is_in_snippets() {
            self.snippets = None;
        }
        self.library = super::library::LibraryState::default();
        self.date = None;
        self.filter = None;
        self.folder = None;
        self.folder_name = None;
        self.clipboard = true;
        self.clip_filter = KindFilter::All;
        self.quicklink = None;
        self.items.clear();
        self.selected = 0;
        self.input.update(cx, |input, cx| {
            input.set_placeholder(clipboard::text().placeholder, cx);
            input.set_suffix(None, cx);
        });
        // Clearing the text searches again (see `set_query`).
        self.input.update(cx, TextInput::clear);
        self.show_clips(cx);
        window.focus(&self.input.focus_handle(cx), cx);
    }

    /// Back to the ordinary search.
    pub(super) fn close_clipboard(&mut self, cx: &mut Context<'_, Self>) {
        if !self.clipboard {
            return;
        }
        self.clipboard = false;
        self.clip_filter = KindFilter::All;
        self.sections.clear();
        self.items.clear();
        self.selected = 0;
        self.input.update(cx, |input, cx| {
            input.set_placeholder(i18n::t().placeholder, cx);
        });
        self.input.update(cx, TextInput::clear);
        let query = self.query.clone();
        self.set_query(query, cx);
    }

    /// Lists the history again, if shown (something new was copied).
    pub fn refresh_clipboard(&mut self, cx: &mut Context<'_, Self>) {
        if self.clipboard {
            self.show_clips(cx);
        }
    }

    /// Pins or unpins the selected entry.
    pub(super) fn toggle_pin(&mut self, cx: &mut Context<'_, Self>) {
        let Some(Action::PasteClip(id)) = self.items.get(self.selected).map(|i| &i.action) else {
            return;
        };
        let id = *id;
        cx.global::<AppState>().clipboard.history.toggle_pin(id);
        self.show_clips(cx);
        self.scroll.scroll_to_item(self.row_of(self.selected));
    }

    /// Shows the next kind of entry only: all, text, links, images, files.
    pub(super) fn cycle_clip_filter(&mut self, cx: &mut Context<'_, Self>) {
        self.clip_filter = self.clip_filter.next();
        self.selected = 0;
        self.show_clips(cx);
    }

    /// The label of the history's tag, with the kind shown when filtered.
    pub(super) fn clipboard_tag(&self) -> String {
        let tag = clipboard::text().tag;
        if self.clip_filter == KindFilter::All {
            format!("📋 {tag}")
        } else {
            format!("📋 {tag} · {}", self.clip_filter.label())
        }
    }

    /// The entries matching the query, under day headings; the row that
    /// switches the history on while it is off.
    pub(super) fn show_clips(&mut self, cx: &mut Context<'_, Self>) {
        let text = clipboard::text();
        let selected_id = self.items.get(self.selected).map(|i| i.id.clone());
        let history = &cx.global::<AppState>().clipboard.history;
        self.fast_items.clear();
        self.file_items.clear();
        self.content_items.clear();
        self.conversion = None;
        self.clocks.clear();
        self.sections = if history.is_enabled() {
            let now = clipboard::now_ms();
            let clips = history.search(&self.query, self.clip_filter, now);
            if clips.is_empty() {
                vec![Section {
                    title: text.section,
                    items: vec![empty_row()],
                }]
            } else {
                day_sections(clips, now, &TimeZone::system())
            }
        } else {
            vec![Section {
                title: text.section,
                items: vec![SearchItem {
                    id: "clipboard:enable".into(),
                    title: text.enable.into(),
                    subtitle: text.enable_subtitle.into(),
                    kind: ItemKind::Command,
                    action: Action::Clipboard(ClipboardCommand::Enable),
                    secondary_action: None,
                    score: 0,
                }],
            }]
        };
        self.items = self
            .sections
            .iter()
            .flat_map(|s| s.items.iter().cloned())
            .collect();
        self.selected = selected_id
            .and_then(|id| self.items.iter().position(|i| i.id == id))
            .unwrap_or(0);
        let (pictures, sources): (Vec<String>, Vec<String>) = self
            .items
            .iter()
            .filter_map(SearchItem::icon_source)
            .partition(|source| source.starts_with(IMAGE_PREFIX));
        icons::request(sources, self.icon_pixels, cx);
        for key in pictures {
            request_picture(key, self.icon_pixels, false, cx);
        }
        self.update_preview(cx);
        cx.notify();
    }

    /// Deletes the selected entry.
    pub(super) fn delete_clip(&mut self, cx: &mut Context<'_, Self>) {
        let Some(Action::PasteClip(id)) = self.items.get(self.selected).map(|i| &i.action) else {
            return;
        };
        let id = *id;
        cx.global::<AppState>().clipboard.history.remove(id);
        // The next entry takes the deleted one's place.
        let next = self.items.get(self.selected + 1).map(|i| i.id.clone());
        self.show_clips(cx);
        if let Some(pos) = next.and_then(|id| self.items.iter().position(|i| i.id == id)) {
            self.selected = pos;
        }
        self.selected = self.selected.min(self.items.len().saturating_sub(1));
        cx.notify();
    }

    /// Runs the history's own actions; `false` for any other action.
    pub(super) fn clipboard_confirm(
        &mut self,
        action: &Action,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        match action {
            Action::Clipboard(ClipboardCommand::Open) => {
                if !self.clipboard {
                    self.open_clipboard(window, cx);
                }
            }
            Action::Clipboard(ClipboardCommand::Enable) => {
                let mut config = cx.global::<AppState>().config.clone();
                config.clipboard.enabled = true;
                if state::apply_config(config, cx).is_ok() {
                    state::save_config(cx).detach();
                }
                self.show_clips(cx);
            }
            Action::Clipboard(ClipboardCommand::Clear) => {
                cx.global::<AppState>().clipboard.history.clear();
                window.remove_window();
            }
            Action::CopyClip(id) | Action::PasteClip(id) => {
                let state = cx.global::<AppState>();
                let history = &state.clipboard.history;
                let Some(clip) = history.get(*id) else {
                    return true;
                };
                let target = state.clipboard.target;
                let written = match clip.kind() {
                    ClipKind::Image => history
                        .image_png(&clip)
                        .ok_or_else(|| "the picture is gone".to_owned())
                        .and_then(|png| {
                            lumen_windows::write_image(&png).map_err(|err| err.to_string())
                        }),
                    ClipKind::Files => {
                        let files: Vec<&str> = clip.files().collect();
                        lumen_windows::write_files(&files).map_err(|err| err.to_string())
                    }
                    ClipKind::Text | ClipKind::Link => {
                        cx.write_to_clipboard(ClipboardItem::new_string(clip.text));
                        Ok(())
                    }
                };
                window.remove_window();
                if let Err(err) = written {
                    log::warn!("cannot put the clipboard entry back: {err}");
                    return true;
                }
                if let (Action::PasteClip(_), Some(target)) = (action, target) {
                    cx.background_executor()
                        .spawn(async move {
                            let pasted = lumen_windows::paste_into(target);
                            if pasted != lumen_windows::Pasted::Yes {
                                log::info!("clipboard entry copied, not pasted: {pasted:?}");
                            }
                        })
                        .detach();
                }
            }
            _ => return false,
        }
        true
    }
}

fn empty_row() -> SearchItem {
    SearchItem {
        id: EMPTY_ID.into(),
        title: clipboard::text().empty.into(),
        subtitle: String::new(),
        kind: ItemKind::Clipboard,
        action: Action::Clipboard(ClipboardCommand::Open),
        secondary_action: None,
        score: 0,
    }
}

/// Loads a picture of the history into the icon or preview cache.
fn request_picture(key: String, size: u32, preview: bool, cx: &mut App) {
    let Some(hash) = key
        .strip_prefix(IMAGE_PREFIX)
        .and_then(|hash| u64::from_str_radix(hash, 16).ok())
    else {
        return;
    };
    let history = cx.global::<AppState>().clipboard.history.clone();
    icons::request_png(
        key,
        size,
        preview,
        move || {
            let clip = history.find_image(hash)?;
            history.image_png(&clip)
        },
        cx,
    );
}

/// A row of the list: the entry's first line, with as subtitle the source
/// of the row's icon: the picture itself, the first copied file, or the
/// program that copied it.
fn clip_row(clip: &Clip) -> SearchItem {
    let icon = match clip.kind() {
        ClipKind::Image => clip.image_key(),
        ClipKind::Files => clip.files().next().map(str::to_owned),
        ClipKind::Text | ClipKind::Link => None,
    };
    SearchItem {
        id: clip.result_id(),
        title: clip.title(),
        subtitle: icon.or_else(|| clip.app.clone()).unwrap_or_default(),
        kind: ItemKind::Clipboard,
        action: Action::PasteClip(clip.id),
        secondary_action: Some(Action::CopyClip(clip.id)),
        score: 0,
    }
}

/// Pinned, then Today, Yesterday, Earlier: the entries keep their order
/// (newest first).
fn day_sections(clips: Vec<Clip>, now: i64, zone: &TimeZone) -> Vec<Section> {
    let (pinned, clips): (Vec<Clip>, Vec<Clip>) = clips.into_iter().partition(|c| c.pinned);
    let mut out = Vec::new();
    if !pinned.is_empty() {
        out.push(Section {
            title: clipboard::text().pinned,
            items: pinned.iter().map(clip_row).collect(),
        });
    }
    let mut sections: Vec<(Day, Section)> = Vec::new();
    for clip in clips {
        let day = Day::of(clip.copied_at, now, zone);
        match sections.last_mut() {
            Some((last, section)) if *last == day => section.items.push(clip_row(&clip)),
            _ => sections.push((
                day,
                Section {
                    title: day.title(),
                    items: vec![clip_row(&clip)],
                },
            )),
        }
    }
    out.extend(sections.into_iter().map(|(_, s)| s));
    out
}

/// The facts under the entry, like Raycast's: where it comes from, its
/// type and size, when it was copied.
fn facts(clip: &Clip, kind: &'static str) -> Vec<(&'static str, String)> {
    let text = clipboard::text();
    let count = |n: usize| i18n::format_integer(u64::try_from(n).unwrap_or(u64::MAX));
    let mut facts = vec![(text.content_type, kind.to_owned())];
    match clip.kind() {
        ClipKind::Image => {
            if let Some(info) = clip.image {
                facts.push((text.dimensions, format!("{} × {}", info.width, info.height)));
                facts.push((text.size, preview::format_size(info.bytes)));
            }
        }
        ClipKind::Files => {
            let files: Vec<&str> = clip.files().collect();
            if let [file] = files.as_slice() {
                facts.push((text.path, (*file).to_owned()));
                let size = (!lumen_core::util::is_remote_path(file))
                    .then(|| std::fs::metadata(file).ok())
                    .flatten()
                    .filter(std::fs::Metadata::is_file);
                if let Some(meta) = size {
                    facts.push((text.size, preview::format_size(meta.len())));
                }
            } else {
                facts.push((text.items, count(files.len())));
            }
        }
        ClipKind::Text => {
            let (characters, words, _) = clip.counts();
            facts.push((text.characters, count(characters)));
            facts.push((text.words, count(words)));
        }
        ClipKind::Link => facts.push((text.characters, count(clip.counts().0))),
    }
    let now = clipboard::now_ms();
    facts.push((
        text.copied,
        clipboard::format_copied_at(clip.copied_at, now, &TimeZone::system()),
    ));
    facts
}

/// One line of the facts: the label on the left, the value on the right,
/// a thin line above.
fn fact_row(label: &'static str, value: impl IntoElement) -> gpui::Div {
    div()
        .h(px(FACT_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .border_t_1()
        .border_color(theme::divider())
        .child(div().flex_none().text_color(theme::muted()).child(label))
        .child(value)
}

/// "Information", then the program that copied the entry (with its icon)
/// and the other facts.
fn render_facts(clip: &Clip, kind: &'static str, cx: &App) -> impl IntoElement {
    let text = clipboard::text();
    let source = clip.app.as_deref().map(|app| {
        let name = lumen_windows::app_display_name(app)
            .unwrap_or_else(|| clip.app_name().unwrap_or(app).to_owned());
        let icon = (!lumen_core::util::is_remote_path(app))
            .then(|| cx.global::<AppState>().images.icons.get(app))
            .flatten();
        div()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .when_some(icon, |d, image| {
                d.child(img(image).size(px(16.)).flex_none())
            })
            .child(div().min_w_0().truncate().child(name))
    });
    let mut rows: Vec<(&'static str, AnyElement)> = Vec::new();
    if let Some(source) = source {
        rows.push((text.source, source.into_any_element()));
    }
    rows.extend(
        facts(clip, kind)
            .into_iter()
            .map(|(label, value)| (label, fact_value(value))),
    );
    information(rows)
}

/// A value of the facts, cut with an ellipsis when too long.
pub(super) fn fact_value(value: String) -> AnyElement {
    div().min_w_0().truncate().child(value).into_any_element()
}

/// "Information", then a line for each fact, like Raycast's: also under
/// the notes and the snippets.
pub(super) fn information(rows: Vec<(&'static str, AnyElement)>) -> gpui::Div {
    let text = clipboard::text();
    div()
        .flex_none()
        .flex()
        .flex_col()
        .text_size(px(12.5))
        .child(
            div()
                .pb_2()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::muted())
                .child(text.information),
        )
        .children(
            rows.into_iter()
                .map(|(label, value)| fact_row(label, value)),
        )
}

/// Physical pixels of the largest picture the panel shows.
pub(super) fn picture_pixels(scale_factor: f32) -> u32 {
    // Truncation is fine: the panel is a few hundred pixels wide.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let pixels = ((theme::DETAIL_WIDTH - 40.) * scale_factor).round() as u32;
    pixels
}

/// What the preview of the selected entry needs: its picture at full
/// panel size, or the thumbnail of the one file copied.
pub(super) fn request_clip_preview(
    item: &SearchItem,
    scale_factor: f32,
    preview_pixels: u32,
    icon_pixels: u32,
    cx: &mut App,
) {
    let (ItemKind::Clipboard, Action::PasteClip(id)) = (item.kind, &item.action) else {
        return;
    };
    let Some(clip) = cx.global::<AppState>().clipboard.history.get(*id) else {
        return;
    };
    let mut icons: Vec<String> = clip
        .files()
        .take(PREVIEW_LINES)
        .chain(clip.app.as_deref())
        .filter(|path| !lumen_core::util::is_remote_path(path))
        .map(str::to_owned)
        .collect();
    icons.dedup();
    icons::request(icons, icon_pixels, cx);
    match clip.kind() {
        ClipKind::Image => {
            if let Some(key) = clip.image_key() {
                request_picture(key, picture_pixels(scale_factor), true, cx);
            }
        }
        ClipKind::Files => {
            let mut files = clip.files();
            if let (Some(file), None) = (files.next(), files.next())
                && !lumen_core::util::is_remote_path(file)
            {
                icons::request_preview(file.to_owned(), preview_pixels, cx);
            }
        }
        ClipKind::Text | ClipKind::Link => {}
    }
}

/// The selected entry in full, then what is known about it, like
/// Raycast's; `None` for any other result.
pub(super) fn render_clip_panel(item: &SearchItem, cx: &App) -> Option<AnyElement> {
    let (ItemKind::Clipboard, Action::PasteClip(id)) = (item.kind, &item.action) else {
        return None;
    };
    let clip = cx.global::<AppState>().clipboard.history.get(*id)?;
    let text = clipboard::text();
    let kind = match clip.kind() {
        ClipKind::Link => text.link,
        ClipKind::Text => text.text,
        ClipKind::Image => text.image,
        ClipKind::Files => text.files,
    };
    let body = match clip.kind() {
        ClipKind::Image => render_picture(&clip, cx),
        ClipKind::Files => render_files(&clip, cx),
        ClipKind::Text | ClipKind::Link => render_text(&clip),
    };
    Some(
        div()
            .w(px(theme::DETAIL_WIDTH))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme::divider())
            .flex()
            .flex_col()
            .px_5()
            .pt_4()
            .gap_4()
            .pb_2()
            .child(body)
            .child(render_facts(&clip, kind, cx))
            .into_any_element(),
    )
}

/// The space above the facts, where the entry itself is shown.
pub(super) fn content_box() -> gpui::Div {
    div().flex_1().min_h_0().overflow_hidden().flex().flex_col()
}

fn render_text(clip: &Clip) -> AnyElement {
    // A copied colour (`#EE5B27`, `rgb(…)`): the colour, like Raycast.
    if let Some(color) = lumen_core::color::Color::parse(&clip.text) {
        return content_box()
            .child(
                super::color_label(super::color_swatch(color), color)
                    .flex_1()
                    .rounded_lg(),
            )
            .into_any_element();
    }
    let (characters, _, lines) = clip.counts();
    let shown: String = clip.text.chars().take(PREVIEW_CHARS).collect();
    let more = lines > PREVIEW_LINES || characters > PREVIEW_CHARS;
    let body = shown.lines().take(PREVIEW_LINES).map(|line| {
        let line = if line.is_empty() { " " } else { line };
        div().child(SharedString::from(line.replace('\t', "    ")))
    });
    content_box()
        .text_size(px(15.))
        .line_height(px(22.))
        .children(body)
        .when(more, |d| {
            d.child(div().text_color(theme::muted()).child("…"))
        })
        .into_any_element()
}

/// The picture, as large as the box allows, keeping its proportions.
fn render_picture(clip: &Clip, cx: &App) -> AnyElement {
    let picture = clip
        .image_key()
        .and_then(|key| cx.global::<AppState>().images.previews.get(&key));
    content_box()
        .items_center()
        .justify_center()
        .child(match picture {
            Some(image) => img(image)
                .size_full()
                .object_fit(gpui::ObjectFit::Contain)
                .into_any_element(),
            None => div()
                .text_size(px(48.))
                .text_color(theme::muted())
                .child("🖼")
                .into_any_element(),
        })
        .into_any_element()
}

/// The copied files by name, with their folder; the thumbnail of a single
/// file above it when the shell has one.
fn render_files(clip: &Clip, cx: &App) -> AnyElement {
    let images = &cx.global::<AppState>().images;
    let files: Vec<&str> = clip.files().collect();
    let thumbnail = match files.as_slice() {
        [file] => images.previews.get(file),
        _ => None,
    };
    let more = files.len().saturating_sub(PREVIEW_LINES);
    let rows = files.iter().take(PREVIEW_LINES).map(|path| {
        let (folder, name) = split_path(path);
        let icon = images.icons.get(path);
        div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(match icon {
                Some(image) => img(image).size(px(16.)).flex_none().into_any_element(),
                None => div().text_size(px(12.)).child("📄").into_any_element(),
            })
            .child(
                div()
                    .flex_none()
                    .max_w(gpui::relative(0.6))
                    .truncate()
                    .child(name.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme::muted())
                    .child(folder.to_owned()),
            )
    });
    content_box()
        .gap_1()
        .text_size(px(13.))
        .line_height(px(19.))
        .when_some(thumbnail, |d, image| {
            d.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(img(image).size_full().object_fit(gpui::ObjectFit::Contain)),
            )
        })
        .children(rows)
        .when(more > 0, |d| {
            d.child(
                div()
                    .text_color(theme::muted())
                    .child(i18n::fill(clipboard::text().more_files, more)),
            )
        })
        .into_any_element()
}

/// Folder and name of a path written with either kind of slash.
fn split_path(path: &str) -> (&str, &str) {
    match path.rfind(['\\', '/']) {
        Some(at) => (&path[..at], &path[at + 1..]),
        None => ("", path),
    }
}
