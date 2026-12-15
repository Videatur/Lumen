//! The emoji grid (`emoji` + <kbd>Tab</kbd>, or Enter on `emoji cuore`),
//! like the GIF grid: one grid across the window instead of the list and
//! its panel. The arrows move in the grid, <kbd>Enter</kbd> pastes the
//! selected emoji where the user was, <kbd>Ctrl</kbd>+<kbd>Enter</kbd>
//! copies it.
//!
//! With nothing typed it shows the most used emoji, then every emoji by
//! group, as the Windows panel does. The emoji are text, drawn with Segoe
//! UI Emoji; only the rows on screen are laid out (GPUI's `list`), and
//! the [`Catalog`] is dropped with the tag.

use std::sync::Arc;

use gpui::{
    AnyElement, App, ClipboardItem, Context, ListAlignment, ListState, SharedString, Window, div,
    list, prelude::*, px,
};
use lumen_core::emoji::{self, Catalog, FREQUENT, font_chars};
use lumen_core::i18n;

use super::{Launcher, Secondary, split_footer, tag, theme};
use crate::state::{self, AppState};

/// Emoji in a row of the grid.
pub(super) const COLUMNS: usize = 10;
const GRID_PADDING: f32 = 12.;
const GAP: f32 = 4.;
const CELL_HEIGHT: f32 = 56.;
const GLYPH_SIZE: f32 = 30.;
const HEADER_HEIGHT: f32 = theme::SECTION_HEADER_HEIGHT;
const EMOJI_FONT: &str = "Segoe UI Emoji";

/// A row of the grid: a heading, or up to [`COLUMNS`] cells.
#[derive(Debug, Clone)]
enum Row {
    Header(SharedString),
    /// The cells `start..start + len` of [`EmojiState::cells`].
    Cells {
        start: usize,
        len: usize,
    },
}

/// The emoji tag, the emoji shown and the selection.
pub(super) struct EmojiState {
    /// The tag (`emoji` + Tab): the query searches the emoji.
    pub tagged: bool,
    /// Every emoji, named in the active language; `None` while loading.
    catalog: Option<Arc<Catalog>>,
    /// The search shown, folded.
    shown: Option<String>,
    /// The emoji shown, by index in the catalog, in the order of the grid
    /// (a frequent emoji is also in its group).
    cells: Vec<usize>,
    rows: Vec<Row>,
    /// For each cell, its row in [`EmojiState::rows`].
    row_of: Vec<usize>,
    selected: usize,
    list: ListState,
}

impl Default for EmojiState {
    fn default() -> Self {
        Self {
            tagged: false,
            catalog: None,
            shown: None,
            cells: Vec::new(),
            rows: Vec::new(),
            row_of: Vec::new(),
            selected: 0,
            list: ListState::new(0, ListAlignment::Top, px(200.)),
        }
    }
}

impl EmojiState {
    /// Lays out `sections` (a heading and its emoji) in rows.
    fn set_sections(&mut self, sections: Vec<(SharedString, Vec<usize>)>) {
        self.cells.clear();
        self.rows.clear();
        self.row_of.clear();
        for (title, emoji) in sections {
            if emoji.is_empty() {
                continue;
            }
            self.rows.push(Row::Header(title));
            for chunk in emoji.chunks(COLUMNS) {
                let start = self.cells.len();
                self.cells.extend_from_slice(chunk);
                self.row_of
                    .extend(std::iter::repeat_n(self.rows.len(), chunk.len()));
                self.rows.push(Row::Cells {
                    start,
                    len: chunk.len(),
                });
            }
        }
        self.selected = 0;
        self.list.reset(self.rows.len());
    }

    /// The emoji selected, if any.
    fn selected_emoji(&self) -> Option<&emoji::Emoji> {
        let index = *self.cells.get(self.selected)?;
        self.catalog.as_ref()?.get(index)
    }
}

impl Launcher {
    fn emoji_enabled(cx: &App) -> bool {
        cx.global::<AppState>().config.emoji.enabled
    }

    fn emoji_blocked_by_other_tag(&self) -> bool {
        self.clipboard
            || self.quicklink.is_some()
            || self.translate.command.is_some()
            || self.maps.tagged
            || self.gifs.tagged
    }

    /// <kbd>Tab</kbd> on an emoji keyword (`emoji`, `emoji cuore`): the
    /// keyword becomes the tag and the words stay. Returns whether it did.
    pub(super) fn emoji_tab(&mut self, cx: &mut Context<'_, Self>) -> bool {
        if self.emoji.tagged
            || self.emoji_blocked_by_other_tag()
            || self.is_folder_search()
            || !Self::emoji_enabled(cx)
        {
            return false;
        }
        let Some(rest) = emoji::split_keyword(&self.query) else {
            return false;
        };
        self.set_emoji_tag(true, rest, cx);
        true
    }

    /// <kbd>Enter</kbd> on the row of `emoji cuore`: the grid of `text`.
    pub(super) fn open_emoji(&mut self, text: String, cx: &mut Context<'_, Self>) {
        self.set_emoji_tag(true, text, cx);
    }

    /// Sets or removes the tag; `text` becomes the query.
    fn set_emoji_tag(&mut self, on: bool, text: String, cx: &mut Context<'_, Self>) {
        let placeholder: SharedString = if on {
            emoji::text().placeholder.into()
        } else {
            i18n::t().placeholder.into()
        };
        self.emoji = EmojiState {
            tagged: on,
            ..EmojiState::default()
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
            Self::load_emoji(cx);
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

    /// Reads the emoji and their names on a background thread (a few
    /// milliseconds), then shows the query's.
    fn load_emoji(cx: &mut Context<'_, Self>) {
        let lang = i18n::lang();
        cx.spawn(async move |this, cx| {
            let catalog = cx
                .background_executor()
                .spawn(async move {
                    let font = lumen_windows::emoji_font();
                    Catalog::load(lang, |glyph| {
                        font.as_ref()
                            .is_none_or(|font| font_chars(glyph).all(|c| font.has(c)))
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.emoji.tagged && this.emoji.catalog.is_none() {
                    this.emoji.catalog = Some(Arc::new(catalog));
                    this.emoji.shown = None;
                    this.search_emoji(cx);
                }
            });
        })
        .detach();
    }

    /// Removes the tag, keeping the text typed.
    pub(super) fn clear_emoji_tag(&mut self, cx: &mut Context<'_, Self>) {
        if self.emoji.tagged {
            let text = self.query.clone();
            self.set_emoji_tag(false, text, cx);
        }
    }

    /// `emoji` → `Tab: cerca emoji` after the text.
    pub(super) fn emoji_hint(&self, cx: &Context<'_, Self>) -> Option<SharedString> {
        if self.emoji.tagged
            || self.emoji_blocked_by_other_tag()
            || self.is_folder_search()
            || !Self::emoji_enabled(cx)
        {
            return None;
        }
        emoji::split_keyword(&self.query)?;
        Some(emoji::text().tab_hint.into())
    }

    /// The tag before the query; clicking it removes it.
    pub(super) fn render_emoji_tag(&self, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        self.emoji.tagged.then(|| {
            tag("emoji-tag", format!("😀 {}", emoji::SECTION))
                .on_click(cx.listener(|this, _, _, cx| this.clear_emoji_tag(cx)))
                .into_any_element()
        })
    }

    /// Shows the emoji of the query: the most used and every group when
    /// it is empty.
    pub(super) fn search_emoji(&mut self, cx: &mut Context<'_, Self>) {
        self.fast_items.clear();
        self.file_items.clear();
        self.content_items.clear();
        self.conversion = None;
        self.clocks.clear();
        self.items.clear();
        self.sections.clear();
        self.input
            .update(cx, |input, cx| input.set_suffix(None, cx));
        let Some(catalog) = self.emoji.catalog.clone() else {
            cx.notify();
            return;
        };
        let key = emoji::fold(self.query.trim());
        if self.emoji.shown.as_deref() == Some(key.as_str()) {
            cx.notify();
            return;
        }
        let t = emoji::text();
        let sections = if key.is_empty() {
            let usage = cx.global::<AppState>().engine.usage();
            let frequent = catalog.frequent(usage, FREQUENT);
            let mut groups: Vec<(SharedString, Vec<usize>)> = t
                .groups
                .iter()
                .map(|title| (SharedString::from(*title), Vec::new()))
                .collect();
            for index in 0..catalog.len() {
                let group = catalog.get(index).map_or(0, |e| usize::from(e.group));
                if let Some((_, emoji)) = groups.get_mut(group) {
                    emoji.push(index);
                }
            }
            std::iter::once((t.frequent.into(), frequent))
                .chain(groups)
                .collect()
        } else {
            vec![(emoji::SECTION.into(), catalog.search(&self.query))]
        };
        self.emoji.set_sections(sections);
        self.emoji.shown = Some(key);
        cx.notify();
    }

    /// Moves the selection one cell sideways (`delta` ±1, across rows) or
    /// one row up or down (`rows` ±1, to the closest column).
    pub(super) fn move_in_emoji_grid(
        &mut self,
        delta: isize,
        rows: isize,
        cx: &mut Context<'_, Self>,
    ) {
        let state = &mut self.emoji;
        let len = state.cells.len();
        if len == 0 {
            return;
        }
        let target = if rows == 0 {
            match state.selected.checked_add_signed(delta) {
                Some(target) if target < len => target,
                _ => return,
            }
        } else {
            let row = state.row_of[state.selected];
            let Some(Row::Cells { start, .. }) = state.rows.get(row) else {
                return;
            };
            let column = state.selected - start;
            // The next row of cells that way, past the headings.
            let mut next = row;
            let found = loop {
                let Some(candidate) = next.checked_add_signed(rows) else {
                    break None;
                };
                next = candidate;
                match state.rows.get(next) {
                    None => break None,
                    Some(Row::Header(_)) => {}
                    Some(Row::Cells { start, len }) => break Some(start + column.min(len - 1)),
                }
            };
            let Some(target) = found else {
                return;
            };
            target
        };
        state.selected = target;
        let row = state.row_of[target];
        // Shows the heading too when the selection reaches a section's
        // first row.
        let reveal = if row > 0 && matches!(state.rows[row - 1], Row::Header(_)) {
            row - 1
        } else {
            row
        };
        if rows < 0 || delta < 0 {
            state.list.scroll_to_reveal_item(reveal);
        }
        state.list.scroll_to_reveal_item(row);
        cx.notify();
    }

    /// <kbd>Enter</kbd> (paste) or <kbd>Ctrl</kbd>+<kbd>Enter</kbd> (copy)
    /// in the grid.
    pub(super) fn emoji_confirm(
        &mut self,
        paste: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(emoji) = self.emoji.selected_emoji() else {
            return;
        };
        let tone = cx.global::<AppState>().config.emoji.skin_tone;
        let text = emoji.with_tone(tone).to_owned();
        let usage_id = emoji.usage_id();
        state::record_usage(&usage_id, cx);
        let target = paste
            .then_some(cx.global::<AppState>().clipboard.target)
            .flatten();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        window.remove_window();
        if let Some(target) = target {
            cx.background_executor()
                .spawn(async move {
                    let pasted = lumen_windows::paste_into(target);
                    if pasted != lumen_windows::Pasted::Yes {
                        log::info!("emoji copied, not pasted: {pasted:?}");
                    }
                })
                .detach();
        }
    }

    /// The window's height while the grid is shown: as tall as it gets.
    pub(super) fn emoji_height() -> f32 {
        theme::INPUT_HEIGHT + 1. + theme::MAX_LIST_HEIGHT + theme::FOOTER_HEIGHT
    }

    /// The footer of the grid: the arrows and Esc on the left, then the
    /// selected emoji's name; paste and copy on the right.
    pub(super) fn emoji_footer(&self) -> (SharedString, SharedString, Option<SharedString>) {
        let t = lumen_core::gifs::text();
        let (keys, actions) =
            split_footer(i18n::t().footer, Some(t.paste), Secondary::Label(t.copy));
        let esc = keys.rsplit(" · ").next().unwrap_or_default();
        let keys = format!("{} · {esc}", t.navigate);
        let selected = self.emoji.selected_emoji();
        let actions = if selected.is_some() {
            actions
        } else {
            String::new()
        };
        let name = selected.map(|e| SharedString::from(e.name.to_string()));
        (keys.into(), actions.into(), name)
    }

    /// The grid, or what is going on.
    pub(super) fn render_emoji_grid(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let message = if self.emoji.catalog.is_none() {
            Some("")
        } else if self.emoji.cells.is_empty() {
            Some(emoji::text().not_found)
        } else {
            None
        };
        if let Some(message) = message {
            return div()
                .flex_1()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(15.))
                .child(message)
                .into_any_element();
        }
        list(
            self.emoji.list.clone(),
            cx.processor(|this, row: usize, _, cx| this.render_emoji_row(row, cx)),
        )
        .flex_1()
        .size_full()
        .py(px(4.))
        .into_any_element()
    }

    fn render_emoji_row(&self, row: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        match self.emoji.rows.get(row) {
            Some(Row::Header(title)) => div()
                .h(px(HEADER_HEIGHT))
                .px(px(GRID_PADDING + 4.))
                .flex()
                .items_end()
                .pb_1()
                .text_size(px(11.))
                .text_color(theme::muted())
                .child(title.clone())
                .into_any_element(),
            Some(Row::Cells { start, len }) => div()
                .flex()
                .gap(px(GAP))
                .px(px(GRID_PADDING))
                .pb(px(GAP))
                .children((*start..start + len).map(|cell| self.render_emoji_cell(cell, cx)))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }

    fn render_emoji_cell(&self, cell: usize, cx: &mut Context<'_, Self>) -> AnyElement {
        let tone = cx.global::<AppState>().config.emoji.skin_tone;
        let glyph = self
            .emoji
            .cells
            .get(cell)
            .and_then(|&i| self.emoji.catalog.as_ref()?.get(i))
            .map_or_default(|e| SharedString::from(e.with_tone(tone).to_owned()));
        let selected = cell == self.emoji.selected;
        #[allow(clippy::cast_precision_loss, reason = "ten columns")]
        let width = (theme::WINDOW_WIDTH - 2. * GRID_PADDING - GAP * (COLUMNS as f32 - 1.))
            / COLUMNS as f32;
        div()
            .id(("emoji", cell))
            .w(px(width))
            .h(px(CELL_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_lg()
            .when(selected, |d| d.bg(theme::selected()))
            .when(!selected, |d| d.hover(|s| s.bg(theme::hover())))
            .cursor_pointer()
            .font_family(EMOJI_FONT)
            .text_size(px(GLYPH_SIZE))
            .child(glyph)
            // A click selects; a click on the selected emoji pastes it.
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.emoji.selected == cell {
                    this.emoji_confirm(true, window, cx);
                } else {
                    this.emoji.selected = cell;
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}
