//! The form that creates or edits a snippet (a name and the code below
//! it), shown inside the launcher window like the settings. The snippets
//! themselves are listed by [`super::library`].
//!
//! Keys: Enter, Tab or ↓ go from the name to the code, Shift+Tab back to
//! the name, Ctrl+Enter saves, Esc cancels.

use gpui::{
    AnyElement, Context, Entity, FocusHandle, Focusable as _, MouseButton, SharedString, Task,
    Window, div, prelude::*, px,
};
use lumen_core::snippets::{Invalid, Snippet};
use lumen_core::{SnippetCommand, i18n};

use super::Launcher;
use super::library::Library;
use crate::state::{self, AppState};
use crate::ui::code_input::CodeInput;
use crate::ui::text_input::TextInput;
use crate::ui::theme;

/// The snippet form, shown instead of the results while open.
pub(super) struct SnippetView {
    /// The name of the snippet being edited; `None` while creating one.
    original: Option<String>,
    name: Entity<TextInput>,
    code: Entity<CodeInput>,
    error: Option<&'static str>,
    /// Opened from the list of snippets, where Esc and saving go back to.
    from_list: bool,
}

/// The background save of `snippets.json`.
pub(super) struct PendingSave {
    _task: Task<()>,
}

impl Launcher {
    pub(super) fn is_in_snippets(&self) -> bool {
        self.snippets.is_some()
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
            SnippetCommand::Manage => self.open_library(Library::Snippets, None, window, cx),
        }
    }

    pub(super) fn open_snippet_editor(
        &mut self,
        snippet: Option<Snippet>,
        from_list: bool,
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
        self.snippets = Some(SnippetView {
            original: snippet.map(|s| s.name),
            name,
            code,
            error: None,
            from_list,
        });
        cx.notify();
    }

    /// Back to the list of snippets, on `select` (a snippet's name).
    fn back_to_list(
        &mut self,
        select: Option<&str>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let select = select.map(|name| {
            Snippet {
                name: name.to_owned(),
                code: String::new(),
            }
            .id()
        });
        self.snippets = None;
        self.open_library(Library::Snippets, select, window, cx);
    }

    /// Back to the search, which finds the snippets as they are now.
    fn close_snippets(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.snippets = None;
        window.focus(&self.input.focus_handle(cx), cx);
        self.refresh(cx);
    }

    fn focus_field(&self, code: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(editor) = &self.snippets else {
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

    /// ↓, Tab (outside the code): to the code.
    pub(super) fn snippets_next(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus_field(true, window, cx);
    }

    /// ↑, Shift+Tab: to the name.
    pub(super) fn snippets_previous(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus_field(false, window, cx);
    }

    /// Enter: from the name to the code.
    pub(super) fn snippets_confirm(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus_field(true, window, cx);
    }

    /// Ctrl+Enter: saves the form.
    pub(super) fn snippets_save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(editor) = &self.snippets else {
            return;
        };
        let name = editor.name.read(cx).text().to_owned();
        let code = editor.code.read(cx).text().to_owned();
        let original = editor.original.clone();
        let from_list = editor.from_list;
        let store = cx.global::<AppState>().snippets.store.clone();
        match store.upsert(original.as_deref(), &name, &code) {
            Err(invalid) => {
                if let Some(editor) = &mut self.snippets {
                    editor.error = Some(invalid.message());
                }
                self.focus_field(invalid == Invalid::EmptyCode, window, cx);
            }
            Ok(snippet) => {
                self.persist_snippets(cx);
                if from_list {
                    self.back_to_list(Some(&snippet.name), window, cx);
                } else {
                    // Show it found, ready to be copied with Enter.
                    self.close_snippets(window, cx);
                    self.input
                        .update(cx, |input, cx| input.set_text_at_end(snippet.name, cx));
                }
            }
        }
    }

    /// Esc: the form goes back where it came from.
    pub(super) fn snippets_dismiss(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match &self.snippets {
            Some(editor) if editor.from_list => {
                let original = editor.original.clone();
                self.back_to_list(original.as_deref(), window, cx);
            }
            _ => self.close_snippets(window, cx),
        }
    }

    /// Saves `snippets.json` in the background; a failure is logged (by
    /// [`state::save_snippets`]).
    pub(super) fn persist_snippets(&mut self, cx: &mut Context<'_, Self>) {
        let save = state::save_snippets(cx);
        let task = cx.spawn(async move |this, cx| {
            let _ = save.await;
            let _ = this.update(cx, |this, _| this.snippet_save = None);
        });
        self.snippet_save = Some(PendingSave { _task: task });
    }

    pub(super) fn render_snippets(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let s = &i18n::t().snippets;
        let Some(editor) = &self.snippets else {
            return div().into_any_element();
        };
        let title: SharedString = if editor.original.is_some() {
            s.edit_title
        } else {
            s.create.title
        }
        .into();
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
                    .child(div().text_size(px(20.)).child("📋"))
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
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(Self::render_editor(editor, window, cx)),
            )
            .child(
                div()
                    .h(px(theme::FOOTER_HEIGHT))
                    .flex_none()
                    .px_5()
                    .flex()
                    .items_center()
                    .border_t_1()
                    .border_color(theme::divider())
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(s.editor_footer),
            )
            .into_any_element()
    }

    fn render_editor(
        editor: &SnippetView,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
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
}
