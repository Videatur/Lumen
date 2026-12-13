//! The settings view: every option of `config.toml`, changed in place,
//! put into effect and saved at once.
//!
//! It replaces the results inside the launcher window, opened from the
//! "`Lumen` settings" result, split like the results and their preview:
//! the categories on the left, the options of the selected one on the right.
//!
//! Keys in the category list: ↑↓ choose a category (its options show at
//! once), → Enter or Tab go to its options, Esc goes back to the search.
//! Keys in the options: ↑↓ move, Enter flips a toggle, cycles a choice or
//! edits a text in place (Enter again saves it), ←→ change toggles, choices
//! and numbers (← on a text goes back to the categories), Tab or Esc go
//! back to the categories; Esc first cancels an edit. The mouse works on
//! both sides.

use gpui::{
    AnimationExt as _, AnyElement, App, Context, Entity, Focusable as _, ScrollHandle,
    SharedString, Task, Window, div, prelude::*, px,
};
use lumen_core::settings::{Group, Invalid, Kind, Setting};
use lumen_core::{Action, Config, SystemCommand, i18n};

use super::{Launcher, drag_area, fade_in};
use crate::state::{self, AppState, ApplyError};
use crate::ui::text_input::TextInput;
use crate::ui::theme;

const ROW_HEIGHT: f32 = 44.0;
const VALUE_WIDTH: f32 = 210.0;
/// The category list, about as wide as the Windows 11 Settings' one
/// relative to the window.
const SIDEBAR_WIDTH: f32 = 196.0;

/// A line of the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Row {
    Option(Setting),
    /// Shown when file-index options changed since startup.
    Restart,
    /// Opens `config.toml` in the default editor.
    OpenFile,
}

/// The side of the view that has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pane {
    Categories,
    Options,
}

enum Status {
    Saved,
    Failed(String),
}

pub(super) struct SettingsView {
    /// The category whose options are shown.
    group: Group,
    pane: Pane,
    /// The option selected in the current category.
    selected: Row,
    /// The option being typed, and its field.
    editor: Option<(Setting, Entity<TextInput>)>,
    /// The last refused value, shown under its option.
    error: Option<(Setting, String)>,
    status: Option<Status>,
    scroll: ScrollHandle,
    save_task: Option<Task<()>>,
}

impl SettingsView {
    fn new() -> Self {
        let group = Group::ALL[0];
        Self {
            group,
            pane: Pane::Categories,
            selected: first_option(group),
            editor: None,
            error: None,
            status: None,
            scroll: ScrollHandle::new(),
            save_task: None,
        }
    }
}

/// The first option of a category, selected when it is opened.
fn first_option(group: Group) -> Row {
    group.settings().next().map_or(Row::OpenFile, Row::Option)
}

/// The rows of a category, in display order.
fn rows(group: Group, cx: &App) -> Vec<Row> {
    let mut rows = Vec::with_capacity(12);
    if state::restart_needed(cx) {
        rows.push(Row::Restart);
    }
    rows.extend(group.settings().map(Row::Option));
    if group == Group::General && cx.global::<AppState>().config_path.is_some() {
        rows.push(Row::OpenFile);
    }
    rows
}

/// Whether a category holds options read only at startup, while a
/// restart is pending: it gets a mark in the category list.
fn waits_for_restart(group: Group, cx: &App) -> bool {
    state::restart_needed(cx) && group.settings().any(Setting::needs_restart)
}

impl Launcher {
    pub(super) fn is_in_settings(&self) -> bool {
        self.settings.is_some()
    }

    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.settings = Some(SettingsView::new());
        window.focus(&self.settings_focus, cx);
        cx.notify();
    }

    /// Back to the search, whose results follow the new options.
    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.settings = None;
        window.focus(&self.input.focus_handle(cx), cx);
        self.refresh(cx);
    }

    /// ↑↓: the next category, or the next option of the category.
    pub(super) fn settings_move(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.cancel_edit(window, cx);
        let Some(view) = &self.settings else {
            return;
        };
        if view.pane == Pane::Categories {
            let current = Group::ALL
                .iter()
                .position(|g| *g == view.group)
                .unwrap_or(0);
            let len = Group::ALL.len();
            let next = if forward {
                (current + 1) % len
            } else {
                (current + len - 1) % len
            };
            self.show_group(Group::ALL[next], cx);
            return;
        }
        let rows = rows(view.group, cx);
        let Some(view) = &mut self.settings else {
            return;
        };
        let current = rows.iter().position(|r| *r == view.selected).unwrap_or(0);
        let next = if forward {
            (current + 1) % rows.len()
        } else {
            (current + rows.len() - 1) % rows.len()
        };
        view.selected = rows[next];
        Self::scroll_to_selected(view, &rows);
        cx.notify();
    }

    /// Shows a category's options from the top, its first option selected.
    fn show_group(&mut self, group: Group, cx: &mut Context<'_, Self>) {
        let Some(view) = &mut self.settings else {
            return;
        };
        if view.group != group {
            view.group = group;
            view.selected = first_option(group);
            view.scroll = ScrollHandle::new();
            view.error = None;
        }
        cx.notify();
    }

    /// Gives the keyboard to the categories or to the options.
    fn focus_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<'_, Self>) {
        if pane == Pane::Categories {
            self.cancel_edit(window, cx);
        }
        let Some(view) = &mut self.settings else {
            return;
        };
        if view.pane != pane {
            view.pane = pane;
            if pane == Pane::Options {
                let rows = rows(view.group, cx);
                if !rows.contains(&view.selected) {
                    view.selected = first_option(view.group);
                }
                Self::scroll_to_selected(view, &rows);
            }
            cx.notify();
        }
    }

    /// Tab and Shift+Tab: from the categories to the options and back.
    pub(super) fn settings_switch_pane(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(view) = &self.settings else {
            return;
        };
        if view.editor.is_some() {
            return;
        }
        let pane = match view.pane {
            Pane::Categories => Pane::Options,
            Pane::Options => Pane::Categories,
        };
        self.focus_pane(pane, window, cx);
    }

    fn scroll_to_selected(view: &SettingsView, rows: &[Row]) {
        if let Some(row) = rows.iter().position(|r| *r == view.selected) {
            // After the category's title.
            view.scroll.scroll_to_item(row + 1);
        }
    }

    pub(super) fn settings_confirm(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(view) = &self.settings else {
            return;
        };
        if view.editor.is_some() {
            self.commit_edit(window, cx);
            return;
        }
        if view.pane == Pane::Categories {
            self.focus_pane(Pane::Options, window, cx);
            return;
        }
        let selected = view.selected;
        self.activate(selected, window, cx);
    }

    fn activate(&mut self, row: Row, window: &mut Window, cx: &mut Context<'_, Self>) {
        match row {
            Row::Option(setting) => match setting.kind() {
                Kind::Toggle | Kind::Choice => {
                    self.change(setting, |config| Ok(setting.step(config, true)), cx);
                }
                Kind::Text | Kind::Number { .. } | Kind::List => {
                    self.start_edit(setting, window, cx);
                }
            },
            Row::Restart => state::restart(cx),
            Row::OpenFile => {
                if let Some(path) = cx.global::<AppState>().config_path.clone() {
                    state::execute(Action::OpenPath(path), cx);
                }
            }
        }
    }

    /// ←→: flip a toggle, cycle a choice, step a number; → opens the
    /// category's options, ← on any other option goes back to the categories.
    pub(super) fn settings_step(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(view) = &self.settings else {
            return;
        };
        if view.editor.is_some() {
            return;
        }
        match (view.pane, view.selected) {
            (Pane::Categories, _) => {
                if forward {
                    self.focus_pane(Pane::Options, window, cx);
                }
            }
            (Pane::Options, Row::Option(setting))
                if !matches!(setting.kind(), Kind::Text | Kind::List) =>
            {
                self.change(setting, |config| Ok(setting.step(config, forward)), cx);
            }
            (Pane::Options, _) => {
                if !forward {
                    self.focus_pane(Pane::Categories, window, cx);
                }
            }
        }
    }

    /// Esc: cancels the edit, otherwise goes back to the categories, then
    /// to the search.
    pub(super) fn settings_dismiss(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(view) = &self.settings else {
            return;
        };
        if view.editor.is_some() {
            self.cancel_edit(window, cx);
        } else if view.pane == Pane::Options {
            self.focus_pane(Pane::Categories, window, cx);
        } else {
            self.close_settings(window, cx);
        }
    }

    fn start_edit(&mut self, setting: Setting, window: &mut Window, cx: &mut Context<'_, Self>) {
        let text = setting.edit_text(&cx.global::<AppState>().config);
        let editor = cx.new(|cx| {
            let mut input = TextInput::new(i18n::t().settings.none, cx).compact();
            input.set_text(text, cx);
            input
        });
        window.focus(&editor.focus_handle(cx), cx);
        if let Some(view) = &mut self.settings {
            view.pane = Pane::Options;
            view.selected = Row::Option(setting);
            view.editor = Some((setting, editor));
            view.error = None;
        }
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(view) = &mut self.settings
            && view.editor.take().is_some()
        {
            view.error = None;
            window.focus(&self.settings_focus, cx);
            cx.notify();
        }
    }

    fn commit_edit(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((setting, editor)) = self.settings.as_ref().and_then(|v| v.editor.clone()) else {
            return;
        };
        let text = editor.read(cx).text().to_owned();
        if self.change(
            setting,
            |config| setting.set_text(config, &text).map(|()| true),
            cx,
        ) {
            if let Some(view) = &mut self.settings {
                view.editor = None;
            }
            window.focus(&self.settings_focus, cx);
        }
    }

    /// Changes one option with `edit`, puts it into effect and saves it.
    /// Returns `false` if the value was refused (the error is shown).
    fn change(
        &mut self,
        setting: Setting,
        edit: impl FnOnce(&mut Config) -> Result<bool, Invalid>,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let mut config = cx.global::<AppState>().config.clone();
        let refused = match edit(&mut config) {
            Ok(false) => return true,
            Ok(true) if config == cx.global::<AppState>().config => return true,
            Ok(true) => match state::apply_config(config, cx) {
                Ok(()) => None,
                Err(ApplyError::HotkeyUnavailable) => {
                    Some(i18n::t().settings.hotkey_unavailable.to_owned())
                }
            },
            Err(invalid) => Some(invalid.message()),
        };
        let Some(view) = &mut self.settings else {
            return false;
        };
        if let Some(message) = refused {
            view.error = Some((setting, message));
            cx.notify();
            return false;
        }
        view.error = None;
        view.status = None;
        // The language may have changed.
        self.input.update(cx, |input, cx| {
            input.set_placeholder(i18n::t().placeholder, cx);
        });
        let save = state::save_config(cx);
        if let Some(view) = &mut self.settings {
            view.save_task = Some(cx.spawn(async move |this, cx| {
                let result = save.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(view) = &mut this.settings {
                        view.save_task = None;
                        view.status = Some(match result {
                            Ok(()) => Status::Saved,
                            Err(err) => Status::Failed(err),
                        });
                        cx.notify();
                    }
                });
            }));
        }
        cx.notify();
        true
    }

    fn click_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<'_, Self>) {
        let editing = self
            .settings
            .as_ref()
            .and_then(|v| v.editor.as_ref())
            .map(|(setting, _)| Row::Option(*setting));
        if editing == Some(row) {
            return; // clicks inside the field place the cursor
        }
        self.cancel_edit(window, cx);
        if let Some(view) = &mut self.settings {
            view.pane = Pane::Options;
            view.selected = row;
        }
        self.activate(row, window, cx);
    }

    fn click_group(&mut self, group: Group, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.focus_pane(Pane::Categories, window, cx);
        self.show_group(group, cx);
    }

    /// Header, categories beside their options, and footer, filling the
    /// window.
    pub(super) fn render_settings(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(view) = &self.settings else {
            return div().into_any_element();
        };
        let rows = rows(view.group, cx);
        // Read once: the rows need `cx` mutably for their listeners.
        let config = cx.global::<AppState>().config.clone();
        let mut options: Vec<AnyElement> = Vec::with_capacity(rows.len() + 1);
        options.push(
            div()
                .h(px(theme::SECTION_HEADER_HEIGHT))
                .flex_none()
                .px_5()
                .flex()
                .items_end()
                .pb_1()
                .text_size(px(11.))
                .text_color(theme::muted())
                .child(view.group.title())
                .into_any_element(),
        );
        options.extend(
            rows.iter()
                .enumerate()
                .map(|(i, &row)| Self::render_row(view, &config, i, row, cx)),
        );
        let categories: Vec<AnyElement> = Group::ALL
            .into_iter()
            .map(|group| Self::render_group(view, group, cx))
            .collect();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                drag_area(div())
                    .h(px(theme::INPUT_HEIGHT))
                    .flex_none()
                    .px_5()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(20.))
                            .text_color(theme::muted())
                            .child("⚙"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(22.))
                            .child(SystemCommand::LumenSettings.title()),
                    ),
            )
            .child(div().h(px(1.)).flex_none().bg(theme::divider()))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .id("settings-categories")
                            .w(px(SIDEBAR_WIDTH))
                            .flex_none()
                            .h_full()
                            .py(px(theme::LIST_PADDING))
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .border_r_1()
                            .border_color(theme::divider())
                            .children(categories),
                    )
                    .child(
                        div()
                            .id("settings")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .py(px(theme::LIST_PADDING))
                            .flex()
                            .flex_col()
                            .overflow_y_scroll()
                            .track_scroll(&view.scroll)
                            .children(options)
                            // Keyed by the category: its options fade in
                            // when it is chosen, like new results.
                            .with_animation(
                                SharedString::from(format!("settings:{:?}", view.group)),
                                fade_in(),
                                Styled::opacity,
                            ),
                    ),
            )
            .child(Self::render_settings_footer(view))
            .into_any_element()
    }

    /// Key hints for the side that has the keyboard, and the save status.
    fn render_settings_footer(view: &SettingsView) -> impl IntoElement + use<> {
        let s = &i18n::t().settings;
        let footer: SharedString = if view.editor.is_some() {
            s.footer_editing.into()
        } else if view.pane == Pane::Categories {
            s.footer_categories.into()
        } else {
            s.footer.into()
        };
        let status = match &view.status {
            Some(Status::Saved) => Some((SharedString::from(s.saved), theme::muted())),
            Some(Status::Failed(err)) => {
                Some((i18n::fill(s.save_failed, err).into(), theme::warning()))
            }
            None => None,
        };
        drag_area(div())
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
            .when_some(status, |d, (text, color)| {
                d.child(div().min_w_0().truncate().text_color(color).child(text))
            })
    }

    /// A category in the list on the left: strongly highlighted while the
    /// list has the keyboard, softly while its options have it.
    fn render_group(view: &SettingsView, group: Group, cx: &mut Context<'_, Self>) -> AnyElement {
        let selected = view.group == group;
        let active = view.pane == Pane::Categories;
        let restart = waits_for_restart(group, cx);
        div()
            .id(SharedString::from(format!("settings-group:{group:?}")))
            .h(px(theme::ITEM_HEIGHT))
            .flex_none()
            .mx_2()
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded_md()
            .cursor_pointer()
            .when(selected && active, |d| d.bg(theme::selected()))
            .when(selected && !active, |d| d.bg(theme::hover()))
            .when(!selected, |d| d.hover(|s| s.bg(theme::hover())))
            .on_click(cx.listener(move |this, _, window, cx| this.click_group(group, window, cx)))
            .child(
                div()
                    .size(px(theme::ICON_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .bg(theme::icon_background())
                    .text_size(px(13.))
                    .child(group.icon()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .when(!selected, |d| d.text_color(theme::muted()))
                    .child(group.title()),
            )
            .when(restart, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(theme::warning())
                        .child("↻"),
                )
            })
            .into_any_element()
    }

    fn render_row(
        view: &SettingsView,
        config: &Config,
        child: usize,
        row: Row,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let s = &i18n::t().settings;
        let selected = view.selected == row && view.pane == Pane::Options;
        // One line per option, like the results: a second line only for a
        // refused value, or under the restart row.
        let (glyph, label, detail, value): (
            Option<&str>,
            SharedString,
            Option<SharedString>,
            Option<AnyElement>,
        ) = match row {
            Row::Option(setting) => {
                let detail = match &view.error {
                    Some((failed, message)) if *failed == setting => Some(message.clone().into()),
                    _ => None,
                };
                let value = Self::render_value(view, setting, config, cx);
                (None, setting.label().into(), detail, Some(value))
            }
            Row::Restart => (
                Some("↻"),
                s.restart_now.into(),
                Some(s.restart_note.into()),
                None,
            ),
            Row::OpenFile => (Some("📝"), s.open_file.into(), None, None),
        };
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
            .when_some(glyph, |d, glyph| {
                d.child(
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
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(14.)).truncate().child(label))
                    .when_some(detail, |d, detail| {
                        d.child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme::warning())
                                .truncate()
                                .child(detail),
                        )
                    }),
            )
            .when_some(value, ParentElement::child)
            .into_any_element()
    }

    /// The control on the right of an option.
    fn render_value(
        view: &SettingsView,
        setting: Setting,
        config: &Config,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let column = || div().w(px(VALUE_WIDTH)).flex_none().flex().justify_end();
        if let Some(on) = setting.is_on(config) {
            return column()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(setting.display(config)),
                )
                .child(
                    div()
                        .w(px(38.))
                        .h(px(22.))
                        .flex_none()
                        .p(px(2.))
                        .rounded_full()
                        .flex()
                        .when(on, |d| d.justify_end().bg(theme::accent()))
                        .when(!on, |d| d.justify_start().bg(theme::icon_background()))
                        .child(div().size(px(18.)).rounded_full().bg(theme::text())),
                )
                .into_any_element();
        }
        if setting.kind() == Kind::Choice {
            let arrow = |id: &'static str, glyph: &'static str, forward: bool| {
                div()
                    .id(id)
                    .px_2()
                    .rounded_md()
                    .text_color(theme::muted())
                    .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.cancel_edit(window, cx);
                        if let Some(view) = &mut this.settings {
                            view.pane = Pane::Options;
                            view.selected = Row::Option(setting);
                        }
                        this.change(setting, |config| Ok(setting.step(config, forward)), cx);
                    }))
                    .child(glyph)
            };
            return column()
                .items_center()
                .gap_1()
                .text_size(px(13.))
                .child(arrow("choice-previous", "‹", false))
                .child(div().min_w_0().truncate().child(setting.display(config)))
                .child(arrow("choice-next", "›", true))
                .into_any_element();
        }
        let field = div()
            .w_full()
            .h(px(30.))
            .px_2()
            .rounded_md()
            .flex()
            .items_center()
            .overflow_hidden()
            .text_size(px(13.));
        let editing = view
            .editor
            .as_ref()
            .filter(|(edited, _)| *edited == setting)
            .map(|(_, editor)| editor.clone());
        let field = if let Some(editor) = editing {
            field
                .border_1()
                .border_color(theme::accent())
                .bg(theme::background())
                .child(editor)
        } else {
            let empty = setting.edit_text(config).trim().is_empty();
            field
                .bg(theme::icon_background())
                .when(empty, |d| d.text_color(theme::muted()))
                .child(div().min_w_0().truncate().child(setting.display(config)))
        };
        column().child(field).into_any_element()
    }
}
