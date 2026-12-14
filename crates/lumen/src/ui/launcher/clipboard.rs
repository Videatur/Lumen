//! The clipboard history in the launcher, like Spotlight's: the entries
//! by day (newest first) on the left, the selected one in full on the
//! right. <kbd>Enter</kbd> pastes it into the window that was active,
//! <kbd>Ctrl</kbd>+<kbd>Enter</kbd> only copies it,
//! <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd> deletes it.

use gpui::{
    AnyElement, App, ClipboardItem, Context, Focusable as _, FontWeight, IntoElement,
    ParentElement as _, SharedString, Styled as _, Window, div, img, prelude::FluentBuilder as _,
    px,
};
use jiff::tz::TimeZone;
use lumen_core::clipboard::{self, Clip, ClipKind, Day};
use lumen_core::sections::Section;
use lumen_core::{Action, ClipboardCommand, ItemKind, SearchItem, i18n};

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
        self.date = None;
        self.filter = None;
        self.folder = None;
        self.folder_name = None;
        self.clipboard = true;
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
            let clips = history.search(&self.query, now);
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
        let sources: Vec<String> = self
            .items
            .iter()
            .filter_map(SearchItem::icon_source)
            .collect();
        icons::request(sources, self.icon_pixels, cx);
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
                let Some(clip) = state.clipboard.history.get(*id) else {
                    return true;
                };
                let target = state.clipboard.target;
                cx.write_to_clipboard(ClipboardItem::new_string(clip.text));
                window.remove_window();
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

/// A row of the list: the entry's first line, with the program that
/// copied it (whose icon the row shows) as its subtitle.
fn clip_row(clip: &Clip) -> SearchItem {
    SearchItem {
        id: clip.result_id(),
        title: clip.title(),
        subtitle: clip.app.clone().unwrap_or_default(),
        kind: ItemKind::Clipboard,
        action: Action::PasteClip(clip.id),
        secondary_action: Some(Action::CopyClip(clip.id)),
        score: 0,
    }
}

/// Today, Yesterday, Earlier: the entries keep their order (newest first).
fn day_sections(clips: Vec<Clip>, now: i64, zone: &TimeZone) -> Vec<Section> {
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
    sections.into_iter().map(|(_, s)| s).collect()
}

/// Program, time and size of an entry, as rows of the preview.
fn facts(clip: &Clip) -> Vec<(&'static str, String)> {
    let text = clipboard::text();
    let (characters, words, lines) = clip.counts();
    let count = |n: usize| i18n::format_integer(u64::try_from(n).unwrap_or(u64::MAX));
    let mut facts = Vec::new();
    if let Some(app) = clip.app_name() {
        facts.push((text.app, app.to_owned()));
    }
    let now = clipboard::now_ms();
    facts.push((
        text.copied,
        clipboard::format_copied_at(clip.copied_at, now, &TimeZone::system()),
    ));
    facts.push((text.characters, count(characters)));
    if clip.kind() == ClipKind::Text {
        facts.push((text.words, count(words)));
        facts.push((text.lines, count(lines)));
    }
    facts
}

fn render_facts(facts: Vec<(&'static str, String)>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .text_size(px(12.))
        .children(facts.into_iter().map(|(label, value)| {
            div()
                .flex()
                .justify_between()
                .gap_4()
                .child(div().text_color(theme::muted()).child(label))
                .child(div().min_w_0().truncate().child(value))
        }))
}

/// The selected entry in full, with what is known about it; `None` for
/// any other result.
pub(super) fn render_clip_panel(item: &SearchItem, cx: &App) -> Option<AnyElement> {
    let (ItemKind::Clipboard, Action::PasteClip(id)) = (item.kind, &item.action) else {
        return None;
    };
    let state = cx.global::<AppState>();
    let clip = state.clipboard.history.get(*id)?;
    let text = clipboard::text();
    let (kind, glyph) = match clip.kind() {
        ClipKind::Link => (text.link, "🔗"),
        ClipKind::Text => (text.text, "📄"),
    };
    let icon = item
        .icon_source()
        .and_then(|source| state.images.icons.get(&source));
    let (characters, _, lines) = clip.counts();
    let facts = facts(&clip);
    let shown: String = clip.text.chars().take(PREVIEW_CHARS).collect();
    let more = lines > PREVIEW_LINES || characters > PREVIEW_CHARS;
    let body = shown.lines().take(PREVIEW_LINES).map(|line| {
        let line = if line.is_empty() { " " } else { line };
        div().child(SharedString::from(line.replace('\t', "    ")))
    });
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
            .py_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(match icon {
                        Some(image) => img(image).size(px(32.)).flex_none().into_any_element(),
                        None => div().text_size(px(26.)).child(glyph).into_any_element(),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(kind),
                            )
                            .when_some(clip.app_name(), |d, app| {
                                d.child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme::muted())
                                        .truncate()
                                        .child(app.to_owned()),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p_3()
                    .rounded_md()
                    .bg(theme::icon_background())
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .children(body)
                    .when(more, |d| {
                        d.child(div().text_color(theme::muted()).child("…"))
                    }),
            )
            .child(render_facts(facts))
            .into_any_element(),
    )
}
