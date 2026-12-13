//! The snippet views, shown inside the launcher window like the settings:
//! the form that creates or edits a snippet (a name and the code below it)
//! and the list that manages them (edit, delete).
//!
//! Form keys: Enter, Tab or ↓ go from the name to the code, Shift+Tab
//! back to the name, Ctrl+Enter saves, Esc cancels. List keys: ↑↓ move,
//! Enter edits, Del deletes (pressed twice), Esc goes back to the search.

use gpui::{
    AnyElement, Context, Entity, FocusHandle, Focusable as _, MouseButton, ScrollHandle,
    SharedString, Task, Window, div, prelude::*, px,
};
use lumen_core::snippets::{Invalid, Snippet};
use lumen_core::{Action, SearchItem, SnippetCommand, i18n};

use super::Launcher;
use crate::state::{self, AppState};
use crate::ui::code_input::CodeInput;
use crate::ui::text_input::TextInput;
use crate::ui::theme;

const ROW_HEIGHT: f32 = 52.0;
/// Lines of code shown in the preview next to the results.
const PREVIEW_LINES: usize = 18;

pub(super) enum SnippetView {
    Editor(Editor),
    Manager(Manager),
}

pub(super) struct Editor {
    /// The name of the snippet being edited; `None` while creating one.
    original: Option<String>,
    name: Entity<TextInput>,
    code: Entity<CodeInput>,
    error: Option<&'static str>,
    /// Opened from the list, where Esc and saving go back to.
    from_manager: bool,
}

pub(super) struct Manager {
    /// 0 is "Create a snippet", then the snippets in order.
    selected: usize,
    /// A snippet waiting for a second Del.
    pending_delete: Option<String>,
    status: Option<(String, bool)>,
    scroll: ScrollHandle,
}

/// The background save of `snippets.json`, and what to say when it ends.
pub(super) struct PendingSave {
    _task: Task<()>,
}

impl Launcher {
    pub(super) fn is_in_snippets(&self) -> bool {
        self.snippets.is_some()
    }

    fn editor(&self) -> Option<&Editor> {
        match &self.snippets {
            Some(SnippetView::Editor(editor)) => Some(editor),
            _ => None,
        }
    }

    fn manager_mut(&mut self) -> Option<&mut Manager> {
        match &mut self.snippets {
            Some(SnippetView::Manager(manager)) => Some(manager),
            _ => None,
        }
    }

    /// From the search results.
    pub(super) fn open_snippets(
        &mut self,
        command: SnippetCommand,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match command {
            SnippetCommand::Create => self.open_snippet_editor(None, false, window, cx),
            SnippetCommand::Manage => self.open_snippet_manager(None, window, cx),
        }
    }

    fn open_snippet_editor(
        &mut self,
        snippet: Option<Snippet>,
        from_manager: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let s = &i18n::t().snippets;
        let name = cx.new(|cx| {
            let mut input = TextInput::new(s.name_placeholder, cx).compact();
            if let Some(snippet) = &snippet {
                input.set_text_at_end(snippet.name.clone(), cx);
            }
            input
        });
        let code = cx.new(|cx| {
            let mut input = CodeInput::new(s.code_placeholder, cx);
            if let Some(snippet) = &snippet {
                input.set_text(&snippet.code, cx);
            }
            input
        });
        window.focus(&name.focus_handle(cx), cx);
        self.snippets = Some(SnippetView::Editor(Editor {
            original: snippet.map(|s| s.name),
            name,
            code,
            error: None,
            from_manager,
        }));
        cx.notify();
    }

    fn open_snippet_manager(
        &mut self,
        select: Option<&str>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let snippets = cx.global::<AppState>().snippets.store.snapshot();
        let selected = select
            .and_then(|name| snippets.iter().position(|s| s.name == name))
            .map_or(0, |i| i + 1);
        let manager = Manager {
            selected,
            pending_delete: None,
            status: None,
            scroll: ScrollHandle::new(),
        };
        manager.scroll.scroll_to_item(selected);
        self.snippets = Some(SnippetView::Manager(manager));
        window.focus(&self.settings_focus, cx);
        cx.notify();
    }

    /// Back to the search, which finds the snippets as they are now.
    fn close_snippets(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.snippets = None;
        window.focus(&self.input.focus_handle(cx), cx);
        self.refresh(cx);
    }

    fn focus_field(&self, code: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(editor) = self.editor() else {
            return;
        };
        let handle: FocusHandle = if code {
            editor.code.focus_handle(cx)
        } else {
            editor.name.focus_handle(cx)
        };
        window.focus(&handle, cx);
        cx.notify();
    }

    /// ↓, Tab (outside the code): next field or next snippet.
    pub(super) fn snippets_next(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.editor().is_some() {
            self.focus_field(true, window, cx);
        } else {
            self.manager_move(true, cx);
        }
    }

    /// ↑, Shift+Tab: previous field or previous snippet.
    pub(super) fn snippets_previous(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.editor().is_some() {
            self.focus_field(false, window, cx);
        } else {
            self.manager_move(false, cx);
        }
    }

    fn manager_move(&mut self, forward: bool, cx: &mut Context<'_, Self>) {
        let rows = cx.global::<AppState>().snippets.store.len() + 1;
        let Some(manager) = self.manager_mut() else {
            return;
        };
        manager.selected = if forward {
            (manager.selected + 1) % rows
        } else {
            (manager.selected + rows - 1) % rows
        };
        manager.pending_delete = None;
        manager.scroll.scroll_to_item(manager.selected);
        cx.notify();
    }

    /// Enter: from the name to the code; in the list, opens the row.
    pub(super) fn snippets_confirm(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.editor().is_some() {
            self.focus_field(true, window, cx);
            return;
        }
        let Some(selected) = self.manager_mut().map(|m| m.selected) else {
            return;
        };
        self.manager_open(selected, window, cx);
    }

    /// Ctrl+Enter: saves the form; in the list, like Enter.
    pub(super) fn snippets_save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(editor) = self.editor() else {
            self.snippets_confirm(window, cx);
            return;
        };
        let name = editor.name.read(cx).text().to_owned();
        let code = editor.code.read(cx).text().to_owned();
        let original = editor.original.clone();
        let from_manager = editor.from_manager;
        let store = cx.global::<AppState>().snippets.store.clone();
        match store.upsert(original.as_deref(), &name, &code) {
            Err(invalid) => {
                if let Some(SnippetView::Editor(editor)) = &mut self.snippets {
                    editor.error = Some(invalid.message());
                }
                self.focus_field(invalid == Invalid::EmptyCode, window, cx);
            }
            Ok(snippet) => {
                self.persist_snippets(i18n::t().snippets.saved.to_owned(), cx);
                if from_manager {
                    self.open_snippet_manager(Some(&snippet.name), window, cx);
                    if let Some(manager) = self.manager_mut() {
                        manager.status = Some((i18n::t().snippets.saved.to_owned(), false));
                    }
                } else {
                    // Show it found, ready to be copied with Enter.
                    self.close_snippets(window, cx);
                    self.input
                        .update(cx, |input, cx| input.set_text_at_end(snippet.name, cx));
                }
            }
        }
    }

    /// Esc: the form goes back where it came from, the list to the search.
    pub(super) fn snippets_dismiss(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match &self.snippets {
            Some(SnippetView::Editor(editor)) if editor.from_manager => {
                let original = editor.original.clone();
                self.open_snippet_manager(original.as_deref(), window, cx);
            }
            _ => self.close_snippets(window, cx),
        }
    }

    /// Del in the list: the first press asks, the second deletes.
    pub(super) fn snippets_delete(&mut self, cx: &mut Context<'_, Self>) {
        let Some(selected) = self.manager_mut().map(|m| m.selected) else {
            return;
        };
        self.manager_delete(selected, cx);
    }

    fn manager_open(&mut self, row: usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        if row == 0 {
            self.open_snippet_editor(None, true, window, cx);
            return;
        }
        let snippet = cx
            .global::<AppState>()
            .snippets
            .store
            .snapshot()
            .get(row - 1)
            .cloned();
        if let Some(snippet) = snippet {
            self.open_snippet_editor(Some(snippet), true, window, cx);
        }
    }

    fn manager_delete(&mut self, row: usize, cx: &mut Context<'_, Self>) {
        let store = cx.global::<AppState>().snippets.store.clone();
        let Some(snippet) = row
            .checked_sub(1)
            .and_then(|i| store.snapshot().get(i).cloned())
        else {
            return;
        };
        let Some(manager) = self.manager_mut() else {
            return;
        };
        manager.selected = row;
        if manager.pending_delete.as_deref() != Some(snippet.name.as_str()) {
            manager.pending_delete = Some(snippet.name);
            manager.status = None;
            cx.notify();
            return;
        }
        store.remove(&snippet.name);
        let message = i18n::fill(i18n::t().snippets.deleted, &snippet.name);
        let rows = store.len() + 1;
        if let Some(manager) = self.manager_mut() {
            manager.pending_delete = None;
            manager.selected = manager.selected.min(rows - 1);
            manager.status = Some((message.clone(), false));
        }
        self.persist_snippets(message, cx);
        cx.notify();
    }

    /// Saves `snippets.json` in the background; the list shows `done`, or
    /// the error.
    fn persist_snippets(&mut self, done: String, cx: &mut Context<'_, Self>) {
        let save = state::save_snippets(cx);
        let task = cx.spawn(async move |this, cx| {
            let result = save.await;
            let _ = this.update(cx, |this, cx| {
                this.snippet_save = None;
                if let Some(manager) = this.manager_mut() {
                    manager.status = Some(match result {
                        Ok(()) => (done, false),
                        Err(err) => (i18n::fill(i18n::t().settings.save_failed, err), true),
                    });
                    cx.notify();
                }
            });
        });
        self.snippet_save = Some(PendingSave { _task: task });
    }

    pub(super) fn render_snippets(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let s = &i18n::t().snippets;
        let (glyph, title, body, footer, status): (
            &str,
            SharedString,
            AnyElement,
            &str,
            Option<(String, bool)>,
        ) = match &self.snippets {
            Some(SnippetView::Editor(editor)) => {
                let title = if editor.original.is_some() {
                    s.edit_title
                } else {
                    s.create.title
                };
                (
                    "📋",
                    title.into(),
                    Self::render_editor(editor, window, cx),
                    s.editor_footer,
                    None,
                )
            }
            Some(SnippetView::Manager(manager)) => (
                "🗂",
                s.manage.title.into(),
                Self::render_manager(manager, cx),
                s.manage_footer,
                manager.status.clone(),
            ),
            None => return div().into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(theme::INPUT_HEIGHT))
                    .flex_none()
                    .px_5()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_size(px(20.)).child(glyph))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(22.))
                            .child(title),
                    ),
            )
            .child(div().h(px(1.)).flex_none().bg(theme::divider()))
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
            .child(
                div()
                    .h(px(theme::FOOTER_HEIGHT))
                    .flex_none()
                    .px_5()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .border_t_1()
                    .border_color(theme::divider())
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(div().flex_none().child(footer))
                    .when_some(status, |d, (text, failed)| {
                        d.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .when(failed, |d| d.text_color(theme::warning()))
                                .child(text),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_editor(editor: &Editor, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let s = &i18n::t().snippets;
        let name_focused = editor.name.focus_handle(cx).is_focused(window);
        let code_focused = editor.code.focus_handle(cx).is_focused(window);
        let label = |text: &'static str| {
            div()
                .text_size(px(11.))
                .text_color(theme::muted())
                .child(text)
        };
        let field_name = editor.name.focus_handle(cx);
        let field_code = editor.code.focus_handle(cx);
        div()
            .size_full()
            .px_5()
            .pt_3()
            .pb_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(label(s.name_label))
            .child(
                div()
                    .id("snippet-name")
                    .h(px(34.))
                    .flex_none()
                    .px_2()
                    .rounded_md()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .bg(theme::icon_background())
                    .border_1()
                    .border_color(if name_focused {
                        theme::accent()
                    } else {
                        theme::divider()
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&field_name, cx);
                    })
                    .child(editor.name.clone()),
            )
            .child(div().h(px(6.)).flex_none())
            .child(label(s.code_label))
            .child(
                div()
                    .id("snippet-code")
                    .flex_1()
                    .min_h_0()
                    .p_2()
                    .rounded_md()
                    .overflow_hidden()
                    .bg(theme::icon_background())
                    .border_1()
                    .border_color(if code_focused {
                        theme::accent()
                    } else {
                        theme::divider()
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.focus(&field_code, cx);
                    })
                    .child(editor.code.clone()),
            )
            .when_some(editor.error, |d, error| {
                d.child(
                    div()
                        .pt_1()
                        .text_size(px(12.))
                        .text_color(theme::warning())
                        .child(error),
                )
            })
            .into_any_element()
    }

    fn render_manager(manager: &Manager, cx: &mut Context<'_, Self>) -> AnyElement {
        let s = &i18n::t().snippets;
        let snippets = cx.global::<AppState>().snippets.store.snapshot();
        let mut rows: Vec<AnyElement> = Vec::with_capacity(snippets.len() + 2);
        rows.push(Self::render_manager_row(
            manager,
            0,
            "＋",
            s.create.title.into(),
            s.create_subtitle.into(),
            false,
            cx,
        ));
        for (i, snippet) in snippets.iter().enumerate() {
            rows.push(Self::render_manager_row(
                manager,
                i + 1,
                "📋",
                snippet.name.clone().into(),
                snippet.first_line().to_owned().into(),
                true,
                cx,
            ));
        }
        if snippets.is_empty() {
            rows.push(
                div()
                    .px_5()
                    .py_4()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(s.empty)
                    .into_any_element(),
            );
        }
        div()
            .id("snippets")
            .size_full()
            .py(px(theme::LIST_PADDING))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&manager.scroll)
            .children(rows)
            .into_any_element()
    }

    fn render_manager_row(
        manager: &Manager,
        row: usize,
        glyph: &'static str,
        title: SharedString,
        detail: SharedString,
        deletable: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let s = &i18n::t().snippets;
        let selected = manager.selected == row;
        let confirming = selected && manager.pending_delete.as_deref() == Some(title.as_ref());
        div()
            .id(("snippet-row", row))
            .h(px(ROW_HEIGHT))
            .flex_none()
            .mx_2()
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded_md()
            .cursor_pointer()
            .when(selected, |d| d.bg(theme::selected()))
            .when(!selected, |d| d.hover(|s| s.bg(theme::hover())))
            .on_click(cx.listener(move |this, _, window, cx| this.manager_open(row, window, cx)))
            .child(
                div()
                    .size(px(theme::ICON_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .bg(theme::icon_background())
                    .text_size(px(16.))
                    .child(glyph),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(14.)).truncate().child(title))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme::muted())
                            .when(deletable, |d| d.font_family(theme::CODE_FONT_FAMILY))
                            .truncate()
                            .child(detail),
                    ),
            )
            .when(confirming, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(theme::warning())
                        .child(s.delete_again),
                )
            })
            .when(deletable, |d| {
                d.child(
                    div()
                        .id(("snippet-delete", row))
                        .flex_none()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .text_size(px(12.))
                        .text_color(if confirming {
                            theme::warning()
                        } else {
                            theme::muted()
                        })
                        .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.manager_delete(row, cx);
                        }))
                        .child(format!("🗑 {}", s.delete)),
                )
            })
            .into_any_element()
    }

    /// The code of the selected snippet, next to the results.
    pub(super) fn render_snippet_preview(item: &SearchItem) -> AnyElement {
        let code = match &item.action {
            Action::CopyToClipboard(code) => code.as_str(),
            _ => "",
        };
        let total = code.lines().count();
        let lines = code.lines().take(PREVIEW_LINES).map(|line| {
            let line = if line.is_empty() { " " } else { line };
            div()
                .h(px(18.))
                .flex_none()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(line.replace('\t', "    "))
        });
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
                    .child(div().text_size(px(26.)).child("📋"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(item.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::muted())
                                    .child(i18n::t().snippets.section),
                            ),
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
                    .font_family(theme::CODE_FONT_FAMILY)
                    .text_size(px(12.))
                    .children(lines)
                    .when(total > PREVIEW_LINES, |d| {
                        d.child(div().text_color(theme::muted()).child("…"))
                    }),
            )
            .into_any_element()
    }
}

/// Lines of a note shown at most in its preview.
const NOTE_PREVIEW_LINES: usize = 24;

/// The text of the selected note, next to the results.
pub(super) fn render_note_preview(note: &lumen_core::notes::Note) -> AnyElement {
    let text = lumen_core::notes::text();
    let modified = lumen_windows::local_time_of(note.modified).map_or_else(
        || text.section.to_owned(),
        |t| format!("{} · {t}", text.section),
    );
    let total = note.text.lines().count();
    let lines = markdown_preview(&note.text, NOTE_PREVIEW_LINES);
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
                .child(div().text_size(px(26.)).child("📝"))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(18.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .truncate()
                                .child(note.display_title()),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::muted())
                                .child(modified),
                        ),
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
                .children(lines)
                .when(total > NOTE_PREVIEW_LINES, |d| {
                    d.child(div().text_color(theme::muted()).child("…"))
                }),
        )
        .into_any_element()
}

/// The first `max` lines of a note, drawn like the editor shows them away
/// from the cursor: Markdown syntax hidden, headings larger, list bullets
/// and task boxes, quotes with a bar, code in a monospace box.
fn markdown_preview(text: &str, max: usize) -> Vec<AnyElement> {
    use gpui::{FontWeight, StyledText};
    use lumen_core::notes::markdown::{self, Block};

    let muted: gpui::Hsla = theme::muted().into();
    let mut rows = Vec::new();
    for (line, md) in text.split('\n').zip(markdown::lines(text)).take(max) {
        let indent = px(8. * f32::from(u16::try_from(md.indent / 2).unwrap_or(8)));
        match md.block {
            Block::Fence => continue,
            Block::Rule => {
                rows.push(
                    div()
                        .flex_none()
                        .py_2()
                        .child(div().h(px(1.)).bg(theme::rule()))
                        .into_any_element(),
                );
                continue;
            }
            Block::Code => {
                let code = if line.is_empty() { " " } else { line };
                rows.push(
                    div()
                        .flex_none()
                        .px_2()
                        .bg(theme::code_background())
                        .font_family(theme::CODE_FONT_FAMILY)
                        .text_size(px(12.))
                        .child(code.to_owned())
                        .into_any_element(),
                );
                continue;
            }
            _ => {}
        }
        let (shown, highlights) = shown_text(line, &md);
        let checked = matches!(md.block, Block::Task { checked: true });
        let body = div()
            .flex_1()
            .min_w_0()
            .child(StyledText::new(shown).with_highlights(highlights));
        let marker = match md.block {
            Block::Bullet => Some("•".to_owned()),
            Block::Task { checked } => Some(if checked { "☑" } else { "☐" }.to_owned()),
            Block::Ordered(n) => Some(format!("{n}.")),
            _ => None,
        };
        let row = div().flex_none().flex().gap_2().pl(indent);
        let row = match md.block {
            Block::Heading(level) => row.child(
                body.text_size(px(match level {
                    1 => 18.,
                    2 => 16.,
                    _ => 14.,
                }))
                .line_height(px(match level {
                    1 => 26.,
                    2 => 23.,
                    _ => 21.,
                }))
                .font_weight(FontWeight::SEMIBOLD),
            ),
            Block::Quote => row.child(
                body.border_l_2()
                    .border_color(theme::quote_bar())
                    .pl_2()
                    .italic()
                    .text_color(theme::quote()),
            ),
            _ => row
                .when_some(marker, |row, marker| {
                    row.child(
                        div()
                            .flex_none()
                            .text_color(if checked {
                                muted
                            } else {
                                theme::accent().into()
                            })
                            .child(marker),
                    )
                })
                .child(body),
        };
        rows.push(row.into_any_element());
    }
    rows
}

/// The text of a note line without its Markdown syntax, and the styles of
/// what is left.
fn shown_text(
    line: &str,
    md: &lumen_core::notes::markdown::Line,
) -> (String, Vec<(std::ops::Range<usize>, gpui::HighlightStyle)>) {
    use gpui::{FontStyle, FontWeight, HighlightStyle, StrikethroughStyle, UnderlineStyle};
    use lumen_core::notes::markdown::{self, Block, style};

    let inline = markdown::inline(line, md.content_start());
    let mut shown = String::new();
    let mut highlights: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let muted: gpui::Hsla = theme::muted().into();
    for (range, bits) in inline.runs() {
        if range.end <= md.content_start() || bits & style::MARKER != 0 {
            continue;
        }
        let range = range.start.max(md.content_start())..range.end;
        let start = shown.len();
        shown.push_str(&line[range]);
        let mut h = HighlightStyle::default();
        if bits & style::BOLD != 0 {
            h.font_weight = Some(FontWeight::BOLD);
        }
        if bits & style::ITALIC != 0 {
            h.font_style = Some(FontStyle::Italic);
        }
        if bits & style::STRIKE != 0 {
            h.strikethrough = Some(StrikethroughStyle {
                thickness: px(1.),
                color: None,
            });
        }
        if bits & style::CODE != 0 {
            h.background_color = Some(theme::code_background().into());
        }
        if bits & style::LINK != 0 {
            h.color = Some(theme::accent().into());
            h.underline = Some(UnderlineStyle {
                thickness: px(1.),
                color: None,
                wavy: false,
            });
        }
        if h != HighlightStyle::default() {
            highlights.push((start..shown.len(), h));
        }
    }
    let checked = matches!(md.block, Block::Task { checked: true });
    if checked {
        highlights = vec![(
            0..shown.len(),
            HighlightStyle {
                color: Some(muted),
                strikethrough: Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                }),
                ..HighlightStyle::default()
            },
        )];
    }
    if shown.trim().is_empty() {
        " ".clone_into(&mut shown);
        highlights.clear();
    }
    (shown, highlights)
}
