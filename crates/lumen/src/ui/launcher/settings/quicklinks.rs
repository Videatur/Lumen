//! The quicklinks category of the settings: the switch, "Add a
//! quicklink", the user's quicklinks (Enter edits, Del twice deletes) and
//! the built-in ones (Enter switches them on and off).
//!
//! The form replaces the options while open: a name, a keyword and an
//! address; Tab and ↑↓ move between the fields, Enter saves, Esc cancels.

use gpui::{
    AnyElement, App, Context, Entity, Focusable as _, Point, SharedString, Window, div, prelude::*,
    px,
};
use lumen_core::quicklinks::{self, Builtin, Quicklink};
use lumen_core::settings::Setting;
use lumen_core::{Config, i18n};

use super::{Launcher, Pane, ROW_HEIGHT, Row, SettingsView};
use crate::state::AppState;
use crate::ui::text_input::TextInput;
use crate::ui::theme;

/// The form that adds or changes a quicklink.
pub(super) struct Form {
    /// The position of the user's quicklink being changed.
    editing: Option<usize>,
    /// Name, keyword, address.
    fields: [Entity<TextInput>; 3],
    focused: usize,
    /// The field refused, and why.
    error: Option<(usize, String)>,
}

/// The rows after the switch.
pub(super) fn rows(rows: &mut Vec<Row>, cx: &App) {
    let config = &cx.global::<AppState>().config.quicklinks;
    rows.push(Row::QuicklinkAdd);
    rows.extend((0..config.links.len()).map(Row::UserQuicklink));
    rows.extend((0..Builtin::ALL.len()).map(Row::BuiltinQuicklink));
}

impl Launcher {
    fn quicklink_view(&mut self) -> Option<&mut SettingsView> {
        self.settings.as_mut()
    }

    /// Whether the form is open (it takes the keys).
    pub(in crate::ui::launcher) fn quicklink_form_open(&self) -> bool {
        self.settings
            .as_ref()
            .is_some_and(|v| v.quicklink_form.is_some())
    }

    /// Enter (or a click) on one of the rows.
    pub(super) fn activate_quicklink(
        &mut self,
        row: Row,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match row {
            Row::QuicklinkAdd => self.open_quicklink_form(None, window, cx),
            Row::UserQuicklink(i) => self.open_quicklink_form(Some(i), window, cx),
            Row::BuiltinQuicklink(i) => {
                let id = Builtin::ALL[i].id;
                self.change(
                    Setting::QuicklinksEnabled,
                    |config| {
                        let disabled = &mut config.quicklinks.disabled;
                        if let Some(pos) = disabled.iter().position(|d| d == id) {
                            disabled.remove(pos);
                        } else {
                            disabled.push(id.to_owned());
                        }
                        Ok(true)
                    },
                    cx,
                );
            }
            _ => {}
        }
    }

    fn open_quicklink_form(
        &mut self,
        editing: Option<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let link = editing
            .and_then(|i| {
                cx.global::<AppState>()
                    .config
                    .quicklinks
                    .links
                    .get(i)
                    .cloned()
            })
            .unwrap_or_default();
        let t = quicklinks::text();
        let field = |placeholder: &'static str, text: String, cx: &mut Context<'_, Self>| {
            cx.new(|cx| {
                let mut input = TextInput::new(placeholder, cx).compact();
                input.set_text_at_end(text, cx);
                input
            })
        };
        let fields = [
            field(t.name, link.name, cx),
            field(t.keyword, link.keyword, cx),
            field("https://example.com/search?q={query}", link.url, cx),
        ];
        window.focus(&fields[0].focus_handle(cx), cx);
        if let Some(view) = self.quicklink_view() {
            view.pane = Pane::Options;
            view.quicklink_delete = None;
            view.quicklink_form = Some(Form {
                editing,
                fields,
                focused: 0,
                error: None,
            });
            // The form takes the rows' place, from the top.
            view.scroll.set_offset(Point::default());
        }
        cx.notify();
    }

    /// Esc: back to the rows, nothing saved.
    pub(super) fn close_quicklink_form(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(view) = self.quicklink_view()
            && let Some(form) = view.quicklink_form.take()
        {
            view.selected = form.editing.map_or(Row::QuicklinkAdd, Row::UserQuicklink);
            window.focus(&self.settings_focus, cx);
            self.reveal_selected(cx);
            cx.notify();
        }
    }

    /// Tab, Shift+Tab, ↑↓: the next or previous field.
    pub(in crate::ui::launcher) fn quicklink_form_move(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus_quicklink_field(None, forward, window, cx);
    }

    fn focus_quicklink_field(
        &mut self,
        index: Option<usize>,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(form) = self
            .quicklink_view()
            .and_then(|v| v.quicklink_form.as_mut())
        else {
            return;
        };
        form.focused = index.unwrap_or(if forward {
            (form.focused + 1) % 3
        } else {
            (form.focused + 2) % 3
        });
        let handle = form.fields[form.focused].focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Enter: checks the fields and saves, or shows what is wrong.
    pub(super) fn save_quicklink_form(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(form) = self
            .settings
            .as_ref()
            .and_then(|v| v.quicklink_form.as_ref())
        else {
            return;
        };
        let [name, keyword, url] = form.fields.each_ref().map(|f| f.read(cx).text().to_owned());
        let editing = form.editing;
        let config = &cx.global::<AppState>().config.quicklinks;
        let link: Quicklink = match quicklinks::validate(config, editing, &name, &keyword, &url) {
            Ok(link) => link,
            Err(invalid) => {
                let field = invalid.field();
                if let Some(form) = self
                    .quicklink_view()
                    .and_then(|v| v.quicklink_form.as_mut())
                {
                    form.error = Some((field, invalid.message()));
                }
                self.focus_quicklink_field(Some(field), true, window, cx);
                return;
            }
        };
        let mut position = editing.unwrap_or(config.links.len());
        let saved = self.change(
            Setting::QuicklinksEnabled,
            |config| {
                let links = &mut config.quicklinks.links;
                match editing {
                    Some(i) if i < links.len() => links[i] = link,
                    _ => {
                        position = links.len();
                        links.push(link);
                    }
                }
                Ok(true)
            },
            cx,
        );
        if saved && let Some(view) = self.quicklink_view() {
            view.quicklink_form = None;
            view.selected = Row::UserQuicklink(position);
            window.focus(&self.settings_focus, cx);
            self.reveal_selected(cx);
        }
        cx.notify();
    }

    /// Del on one of the user's quicklinks: the first press asks, the
    /// second deletes it.
    pub(in crate::ui::launcher) fn delete_quicklink(&mut self, cx: &mut Context<'_, Self>) {
        let Some(view) = self.quicklink_view() else {
            return;
        };
        if view.pane != Pane::Options || view.quicklink_form.is_some() {
            return;
        }
        let Row::UserQuicklink(index) = view.selected else {
            return;
        };
        if view.quicklink_delete != Some(index) {
            view.quicklink_delete = Some(index);
            cx.notify();
            return;
        }
        view.quicklink_delete = None;
        let deleted = self.change(
            Setting::QuicklinksEnabled,
            |config| {
                let links = &mut config.quicklinks.links;
                if index < links.len() {
                    links.remove(index);
                }
                Ok(true)
            },
            cx,
        );
        if deleted && let Some(view) = self.quicklink_view() {
            let left = cx.global::<AppState>().config.quicklinks.links.len();
            view.selected = if left == 0 {
                Row::QuicklinkAdd
            } else {
                Row::UserQuicklink(index.min(left - 1))
            };
            self.reveal_selected(cx);
        }
        cx.notify();
    }

    /// A row of the category: add, the user's quicklinks, the built-in ones.
    pub(super) fn render_quicklink_row(
        view: &SettingsView,
        config: &Config,
        row: Row,
        child: usize,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let t = quicklinks::text();
        let selected = view.selected == row && view.pane == Pane::Options;
        let (glyph, title, detail, value): (
            &str,
            SharedString,
            Option<SharedString>,
            Option<AnyElement>,
        ) = match row {
            Row::UserQuicklink(i) => {
                let link = config.quicklinks.links.get(i).cloned().unwrap_or_default();
                let detail = (view.quicklink_delete == Some(i)).then(|| t.delete_again.into());
                let value = keyword_chip(&link.keyword);
                ("🔗", link.name.into(), detail, Some(value))
            }
            Row::BuiltinQuicklink(i) => {
                let builtin = Builtin::ALL[i];
                let on = !config.quicklinks.disabled.iter().any(|d| d == builtin.id);
                let keywords = builtin.keywords().join(" · ");
                let value = div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(keyword_chip(&keywords))
                    .child(switch(on))
                    .into_any_element();
                ("🌐", builtin.display_name().into(), None, Some(value))
            }
            _ => ("＋", t.add.into(), None, None),
        };
        let warning = detail.is_some();
        div()
            .id(("setting-row", child))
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
            .on_click(cx.listener(move |this, _, window, cx| this.click_row(row, window, cx)))
            .child(
                div()
                    .size(px(theme::ICON_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .bg(theme::icon_background())
                    .text_size(px(14.))
                    .child(glyph.to_owned()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(14.)).truncate().child(title))
                    .when_some(detail, |d, detail| {
                        d.child(
                            div()
                                .text_size(px(11.))
                                .when(warning, |d| d.text_color(theme::warning()))
                                .truncate()
                                .child(detail),
                        )
                    }),
            )
            .when_some(value, ParentElement::child)
            .into_any_element()
    }

    /// The form, in place of the category's rows.
    pub(super) fn render_quicklink_form(
        form: &Form,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let t = quicklinks::text();
        let title = if form.editing.is_some() {
            t.edit_title
        } else {
            t.new_title
        };
        let mut out = vec![
            div()
                .h(px(theme::SECTION_HEADER_HEIGHT))
                .flex_none()
                .px_5()
                .flex()
                .items_end()
                .pb_1()
                .text_size(px(11.))
                .text_color(theme::muted())
                .child(title)
                .into_any_element(),
        ];
        let labels = [t.name, t.keyword, t.url];
        for (index, (label, field)) in labels.into_iter().zip(form.fields.iter()).enumerate() {
            let focused = form.focused == index;
            let note: Option<(SharedString, bool)> = match &form.error {
                Some((failed, message)) if *failed == index => Some((message.clone().into(), true)),
                _ if index == 2 => Some((t.url_note.into(), false)),
                _ => None,
            };
            out.push(
                div()
                    .id(("quicklink-field", index))
                    .flex_none()
                    .mx_2()
                    .px_3()
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .rounded_md()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.focus_quicklink_field(Some(index), true, window, cx);
                    }))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(label),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(30.))
                            .px_2()
                            .rounded_md()
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .text_size(px(13.))
                            .bg(theme::icon_background())
                            .when(focused, |d| {
                                d.border_1()
                                    .border_color(theme::accent())
                                    .bg(theme::background())
                            })
                            .child(field.clone()),
                    )
                    .when_some(note, |d, (note, warning)| {
                        d.child(
                            div()
                                .text_size(px(11.))
                                .text_color(if warning {
                                    theme::warning()
                                } else {
                                    theme::muted()
                                })
                                .child(note),
                        )
                    })
                    .into_any_element(),
            );
        }
        out
    }
}

/// The footer while the form is open, or a user's quicklink is selected.
pub(super) fn footer(view: &SettingsView) -> Option<&'static str> {
    let snippets = &i18n::t().snippets;
    if view.quicklink_form.is_some() {
        Some(snippets.editor_footer)
    } else if view.pane == Pane::Options && matches!(view.selected, Row::UserQuicklink(_)) {
        Some(snippets.manage_footer)
    } else {
        None
    }
}

fn keyword_chip(keyword: &str) -> AnyElement {
    div()
        .flex_none()
        .max_w(px(150.))
        .truncate()
        .px(px(6.))
        .py(px(1.))
        .rounded_md()
        .bg(theme::icon_background())
        .text_size(px(12.))
        .text_color(theme::muted())
        .child(SharedString::from(keyword.to_owned()))
        .into_any_element()
}

fn switch(on: bool) -> AnyElement {
    div()
        .w(px(38.))
        .h(px(22.))
        .flex_none()
        .p(px(2.))
        .rounded_full()
        .flex()
        .when(on, |d| d.justify_end().bg(theme::accent()))
        .when(!on, |d| d.justify_start().bg(theme::switch_off()))
        .child(div().size(px(18.)).rounded_full().bg(theme::switch_knob()))
        .into_any_element()
}
