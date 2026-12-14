//! The notes window: one note at a time, written in Markdown, in a window
//! that floats above the others (like Raycast Notes). It is shown and
//! hidden by its own global shortcut, or opened from the launcher ("Create
//! a note", a note found by its title).
//!
//! <kbd>Ctrl</kbd>+<kbd>N</kbd> starts a new note, <kbd>Ctrl</kbd>+<kbd>P</kbd>
//! lists the notes (and the recently deleted ones) to open, restore or
//! delete one. Notes are saved as they are typed.

use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, KeyBinding, MouseButton,
    ScrollHandle, SharedString, Subscription, Task, Window, WindowBackgroundAppearance,
    WindowBounds, WindowControlArea, WindowKind, WindowOptions, actions, div, point, prelude::*,
    px, size,
};
use lumen_core::notes::{self, Note, WindowGeometry};
use lumen_core::{Config, i18n, matcher};

use super::note_editor::{EditorChanged, NoteEditor};
use super::text_input::{TextChanged, TextInput};
use super::theme;
use crate::state::AppState;

actions!(
    notes,
    [
        NewNote,
        BrowseNotes,
        CloseNotes,
        DeleteNote,
        SelectNext,
        SelectPrevious,
        OpenSelected
    ]
);

const CONTEXT: &str = "NotesWindow";
/// Only while the note list is open: the editor takes these keys otherwise.
const BROWSER_CONTEXT: &str = "NotesBrowser";
const DEFAULT_WIDTH: f32 = 480.;
const DEFAULT_HEIGHT: f32 = 560.;
const MIN_WIDTH: f32 = 320.;
const MIN_HEIGHT: f32 = 240.;
const HEADER_HEIGHT: f32 = 40.;
const FOOTER_HEIGHT: f32 = 30.;
const ROW_HEIGHT: f32 = 44.;
const BROWSER_HEADER_HEIGHT: f32 = 28.;
/// Pause in typing before the note is written to disk.
const SAVE_DELAY: Duration = Duration::from_millis(400);
/// Pause after a move or resize before the window's place is written.
const GEOMETRY_DELAY: Duration = Duration::from_millis(500);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-n", NewNote, Some(CONTEXT)),
        KeyBinding::new("ctrl-p", BrowseNotes, Some(CONTEXT)),
        KeyBinding::new("escape", CloseNotes, Some(CONTEXT)),
        KeyBinding::new("ctrl-w", CloseNotes, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-delete", DeleteNote, Some(CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(BROWSER_CONTEXT)),
        KeyBinding::new("up", SelectPrevious, Some(BROWSER_CONTEXT)),
        KeyBinding::new("enter", OpenSelected, Some(BROWSER_CONTEXT)),
    ]);
}

/// Which note the window shows when it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// The note opened last, or a new one if there is none.
    Last,
    /// A new, empty note.
    New,
    /// The note with this id.
    Note(String),
}

/// Shows the notes window, or closes it if it has the focus (the notes
/// shortcut).
pub fn toggle(cx: &mut App) {
    let notes = &cx.global::<AppState>().notes;
    if notes.opening {
        return;
    }
    if let Some(window) = notes.window {
        let closed = window.update(cx, |view, window, cx| {
            if window.is_window_active() {
                view.close(window, cx);
            } else {
                window.activate_window();
                window.focus(&view.editor.focus_handle(cx), cx);
            }
        });
        if closed.is_ok() {
            return;
        }
    }
    open(Target::Last, cx);
}

/// Shows the notes window on `target`.
pub fn open(target: Target, cx: &mut App) {
    super::refresh_theme(cx);
    let notes = &mut cx.global_mut::<AppState>().notes;
    if notes.opening {
        notes.pending = Some(target);
        return;
    }
    if let Some(window) = notes.window {
        let shown = window.update(cx, |view, window, cx| {
            view.show(&target, window, cx);
            window.activate_window();
        });
        if shown.is_ok() {
            return;
        }
    }
    cx.global_mut::<AppState>().notes.opening = true;
    let (bounds, display_id) = initial_bounds(cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        titlebar: None,
        kind: WindowKind::Normal,
        // Shown once it is a tool window: the taskbar only reads the
        // style of a window when it appears.
        show: false,
        focus: true,
        is_movable: true,
        is_resizable: true,
        is_minimizable: false,
        window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
        window_background: WindowBackgroundAppearance::Blurred,
        app_id: Some("Lumen".to_owned()),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| NotesWindow::new(&target, window, cx))
    });
    cx.spawn(async move |cx| {
        let result = opening.await;
        cx.update(|cx| {
            let on_top = cx.global::<AppState>().config.notes.always_on_top;
            let notes = &mut cx.global_mut::<AppState>().notes;
            notes.opening = false;
            let pending = notes.pending.take();
            match result {
                Ok(handle) => {
                    notes.window = Some(handle);
                    let _ = handle.update(cx, |view, window, cx| {
                        if let Some(hwnd) = super::raw_hwnd(window) {
                            lumen_windows::make_floating(hwnd, on_top);
                        }
                        if let Some(target) = &pending {
                            view.show(target, window, cx);
                        }
                        window.activate_window();
                        window.focus(&view.editor.focus_handle(cx), cx);
                    });
                }
                Err(err) => log::error!("cannot open the notes window: {err:#}"),
            }
        });
    })
    .detach();
}

/// Puts the open notes window above the others, or back among them.
pub fn apply_always_on_top(cx: &mut App) {
    let state = cx.global::<AppState>();
    let on_top = state.config.notes.always_on_top;
    if let Some(window) = state.notes.window {
        let _ = window.update(cx, |_, window, _| {
            if let Some(hwnd) = super::raw_hwnd(window) {
                lumen_windows::set_always_on_top(hwnd, on_top);
            }
        });
    }
}

/// Where the window was last, if that is still on a display; else the
/// centre of the primary display. GPUI's logical pixels are per display
/// (physical pixels divided by its scale), so the display goes with them.
fn initial_bounds(cx: &App) -> (Bounds<gpui::Pixels>, Option<gpui::DisplayId>) {
    let saved = Config::notes_window_path()
        .as_deref()
        .and_then(WindowGeometry::load);
    if let Some(g) = saved {
        let bounds = Bounds::new(
            point(px(g.x), px(g.y)),
            size(px(g.width.max(MIN_WIDTH)), px(g.height.max(MIN_HEIGHT))),
        );
        // The title bar must be reachable to drag the window back.
        let grab = point(
            bounds.origin.x + px(40.),
            bounds.origin.y + px(HEADER_HEIGHT / 2.),
        );
        if let Some(display) = cx.displays().iter().find(|d| d.bounds().contains(&grab)) {
            return (bounds, Some(display.id()));
        }
    }
    let window_size = size(px(DEFAULT_WIDTH), px(DEFAULT_HEIGHT));
    let bounds = match cx.primary_display() {
        Some(display) => {
            let area = display.bounds();
            Bounds::new(
                point(
                    area.origin.x + (area.size.width - window_size.width) / 2.,
                    area.origin.y + (area.size.height - window_size.height) / 2.,
                ),
                window_size,
            )
        }
        None => Bounds::centered(None, window_size, cx),
    };
    (bounds, None)
}

/// A row of the note list.
#[derive(Debug, Clone)]
struct Row {
    note: Note,
    /// In "recently deleted": Enter restores it.
    deleted: bool,
}

/// The list of notes, shown instead of the editor (<kbd>Ctrl</kbd>+<kbd>P</kbd>).
struct Browser {
    input: Entity<TextInput>,
    rows: Vec<Row>,
    selected: usize,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

pub struct NotesWindow {
    editor: Entity<NoteEditor>,
    /// The note in the editor.
    note_id: Option<String>,
    browser: Option<Browser>,
    /// Writes the note after a pause in typing.
    save_task: Option<Task<()>>,
    /// The editor has text not yet given to the store.
    dirty: bool,
    geometry_task: Option<Task<()>>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for NotesWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl NotesWindow {
    fn new(target: &Target, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let editor = cx.new(|cx| NoteEditor::new(notes::text().placeholder, cx));
        let subscriptions = vec![
            cx.subscribe(&editor, |this, _, _: &EditorChanged, cx| {
                this.dirty = true;
                this.schedule_save(cx);
                cx.notify();
            }),
            cx.observe_window_bounds(window, |this, window, cx| {
                this.schedule_geometry_save(window, cx);
            }),
        ];
        // Alt+F4 and the like: write what was typed first.
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = view.update(cx, Self::leave_note);
            true
        });
        let mut this = Self {
            editor,
            note_id: None,
            browser: None,
            save_task: None,
            dirty: false,
            geometry_task: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        this.show(target, window, cx);
        this
    }

    /// Opens `target` in the editor.
    fn show(&mut self, target: &Target, window: &mut Window, cx: &mut Context<'_, Self>) {
        let store = cx.global::<AppState>().notes.store.clone();
        let note = match target {
            Target::Note(id) => store.get(id).filter(|n| !n.is_deleted()),
            Target::Last => store.last_opened(),
            Target::New => None,
        };
        if let Some(note) = &note
            && self.note_id.as_deref() == Some(note.id.as_str())
        {
            self.close_browser(window, cx);
            return;
        }
        if *target == Target::New
            && let Some(id) = &self.note_id
            && store.get(id).is_some_and(|n| n.is_blank())
            && self.editor.read(cx).text().trim().is_empty()
        {
            // Already on an empty note.
            self.close_browser(window, cx);
            return;
        }
        self.leave_note(cx);
        let now = notes::now();
        let note = note.unwrap_or_else(|| store.create(now));
        store.mark_opened(&note.id, now);
        self.note_id = Some(note.id.clone());
        self.editor
            .update(cx, |editor, cx| editor.set_text(&note.text, cx));
        self.dirty = false;
        self.browser = None;
        window.focus(&self.editor.focus_handle(cx), cx);
        let notes = &cx.global::<AppState>().notes;
        if let Some(saver) = &notes.saver
            && !note.is_blank()
        {
            saver.save_index(&notes.store);
        }
        cx.notify();
    }

    /// Writes the note being left, or forgets it if it is empty.
    fn leave_note(&mut self, cx: &mut Context<'_, Self>) {
        self.flush(cx);
        let Some(id) = self.note_id.take() else {
            return;
        };
        let notes = &cx.global::<AppState>().notes;
        if notes.store.get(&id).is_some_and(|n| n.is_blank()) {
            notes.store.remove(&id);
            if let Some(saver) = &notes.saver {
                saver.remove(id, &notes.store);
            }
        }
    }

    /// Gives the editor's text to the store and writes it, now.
    fn flush(&mut self, cx: &mut Context<'_, Self>) {
        self.save_task = None;
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let Some(id) = &self.note_id else {
            return;
        };
        let text = self.editor.read(cx).text().to_owned();
        let notes = &cx.global::<AppState>().notes;
        if let Some(note) = notes.store.set_text(id, &text, notes::now())
            && let Some(saver) = &notes.saver
        {
            if note.is_blank() {
                // Emptied: nothing to keep on disk.
                saver.remove(note.id, &notes.store);
            } else {
                saver.save_note(note, &notes.store);
            }
        }
    }

    fn schedule_save(&mut self, cx: &mut Context<'_, Self>) {
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, Self::flush);
        }));
    }

    fn schedule_geometry_save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let bounds = window.bounds();
        if window.is_maximized() || window.is_fullscreen() {
            return;
        }
        self.geometry_task = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(GEOMETRY_DELAY).await;
            let Some(path) = Config::notes_window_path() else {
                return;
            };
            let geometry = WindowGeometry {
                x: bounds.origin.x.into(),
                y: bounds.origin.y.into(),
                width: bounds.size.width.into(),
                height: bounds.size.height.into(),
            };
            cx.background_executor()
                .spawn(async move {
                    if let Err(err) = geometry.save(&path) {
                        log::warn!("cannot save the notes window's place: {err}");
                    }
                })
                .await;
        }));
    }

    /// Writes the note and closes the window.
    fn close(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.leave_note(cx);
        window.remove_window();
    }

    fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.show(&Target::New, window, cx);
    }

    /// Esc closes the list first, then the window.
    fn on_close(&mut self, _: &CloseNotes, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.browser.is_some() {
            self.close_browser(window, cx);
        } else {
            self.close(window, cx);
        }
    }

    fn close_browser(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.browser.take().is_some() {
            window.focus(&self.editor.focus_handle(cx), cx);
            cx.notify();
        }
    }

    fn browse(&mut self, _: &BrowseNotes, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.browser.is_some() {
            self.close_browser(window, cx);
            return;
        }
        // The note being written shows with its latest text.
        self.flush(cx);
        let input = cx.new(|cx| TextInput::new(notes::text().search_placeholder, cx).compact());
        let subscription = cx.subscribe(&input, |this, _, _: &TextChanged, cx| {
            this.refresh_rows(cx);
        });
        window.focus(&input.focus_handle(cx), cx);
        self.browser = Some(Browser {
            input,
            rows: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        });
        self.refresh_rows(cx);
    }

    /// Lists the notes matching the list's search field.
    fn refresh_rows(&mut self, cx: &mut Context<'_, Self>) {
        let store = cx.global::<AppState>().notes.store.clone();
        let current = self.note_id.clone();
        let Some(browser) = &mut self.browser else {
            return;
        };
        let query_text = browser.input.read(cx).text().to_owned();
        let query = matcher::Query::parse(&query_text);
        let matches = |note: &Note| match &query {
            None => true,
            Some(query) => {
                matcher::score(query, &note.title()).is_some()
                    || note
                        .text
                        .to_lowercase()
                        .contains(&query.raw.trim().to_lowercase())
            }
        };
        let active = store
            .active()
            .into_iter()
            // The empty note being written is listed too; others are not.
            .filter(|n| !n.is_blank() || current.as_deref() == Some(n.id.as_str()))
            .filter(|n| matches(n))
            .map(|note| Row {
                note,
                deleted: false,
            });
        let deleted = store
            .deleted()
            .into_iter()
            .filter(|n| matches(n))
            .map(|note| Row {
                note,
                deleted: true,
            });
        browser.rows = active.chain(deleted).collect();
        browser.selected = browser
            .rows
            .iter()
            .position(|r| query.is_none() && current.as_deref() == Some(r.note.id.as_str()))
            .unwrap_or(0);
        browser.scroll.scroll_to_item(browser.selected);
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(browser) = &mut self.browser
            && browser.selected + 1 < browser.rows.len()
        {
            browser.selected += 1;
            browser.scroll.scroll_to_item(browser.selected);
            cx.notify();
        }
    }

    fn select_previous(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(browser) = &mut self.browser
            && browser.selected > 0
        {
            browser.selected -= 1;
            browser.scroll.scroll_to_item(browser.selected);
            cx.notify();
        }
    }

    /// Enter opens the selected note, or restores a deleted one.
    fn open_selected(&mut self, _: &OpenSelected, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(row) = self
            .browser
            .as_ref()
            .and_then(|b| b.rows.get(b.selected))
            .cloned()
        else {
            return;
        };
        self.open_row(&row, window, cx);
    }

    fn open_row(&mut self, row: &Row, window: &mut Window, cx: &mut Context<'_, Self>) {
        if row.deleted {
            let notes = &cx.global::<AppState>().notes;
            notes.store.restore(&row.note.id, notes::now());
            if let Some(saver) = &notes.saver {
                saver.save_index(&notes.store);
            }
        }
        self.show(&Target::Note(row.note.id.clone()), window, cx);
    }

    /// Ctrl+Shift+Del: in the list, deletes the selected note (for good
    /// in "recently deleted"); in the editor, the note being written.
    fn delete_note(&mut self, _: &DeleteNote, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (id, already_deleted) = match &self.browser {
            Some(browser) => match browser.rows.get(browser.selected) {
                Some(row) => (row.note.id.clone(), row.deleted),
                None => return,
            },
            None => match &self.note_id {
                Some(id) => (id.clone(), false),
                None => return,
            },
        };
        if self.note_id.as_deref() == Some(id.as_str()) {
            self.flush(cx);
        }
        let notes = &cx.global::<AppState>().notes;
        let blank = notes.store.get(&id).is_some_and(|n| n.is_blank());
        if already_deleted || blank {
            notes.store.remove(&id);
            if let Some(saver) = &notes.saver {
                saver.remove(id.clone(), &notes.store);
            }
        } else {
            notes.store.delete(&id, notes::now());
            if let Some(saver) = &notes.saver {
                saver.save_index(&notes.store);
            }
        }
        if self.note_id.as_deref() == Some(id.as_str()) {
            // On to the note written before it, or a new one.
            self.note_id = None;
            let in_browser = self.browser.is_some();
            self.show(&Target::Last, window, cx);
            if in_browser {
                self.browse(&BrowseNotes, window, cx);
            }
        } else {
            self.refresh_rows(cx);
        }
    }

    fn title(&self, cx: &App) -> String {
        let text = self.editor.read(cx).text();
        let note = Note {
            id: String::new(),
            text: text.to_owned(),
            created: 0,
            modified: 0,
            opened: 0,
            deleted: None,
        };
        note.display_title()
    }

    fn word_count(&self, cx: &App) -> String {
        let n = self.editor.read(cx).text().split_whitespace().count();
        let t = notes::text();
        #[allow(clippy::cast_precision_loss, reason = "a word count")]
        let template = if i18n::plural_is_one(i18n::lang(), n as f64) {
            t.words_one
        } else {
            t.words_other
        };
        i18n::fill(template, i18n::format_integer(n as u64))
    }

    fn render_header(&self, cx: &App) -> impl IntoElement {
        drag_area(div())
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme::muted())
            .child(div().truncate().child(if self.browser.is_some() {
                notes::text().section.to_owned()
            } else {
                self.title(cx)
            }))
    }

    fn render_footer(&self, cx: &App) -> impl IntoElement {
        let t = notes::text();
        let (left, right): (SharedString, SharedString) = if self.browser.is_some() {
            (t.browser_footer.into(), SharedString::default())
        } else {
            (t.editor_footer.into(), self.word_count(cx).into())
        };
        drag_area(div())
            .h(px(FOOTER_HEIGHT))
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .border_t_1()
            .border_color(theme::divider())
            .text_size(px(12.))
            .text_color(theme::muted())
            .child(div().truncate().child(left))
            .child(div().flex_none().child(right))
    }

    fn render_browser(browser: &Browser, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = notes::text();
        let mut list = div()
            .id("notes-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&browser.scroll)
            .py_1();
        if browser.rows.is_empty() {
            list = list.child(
                div()
                    .px_4()
                    .py_3()
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .child(t.empty),
            );
        }
        let first_deleted = browser.rows.iter().position(|r| r.deleted);
        for (index, row) in browser.rows.iter().enumerate() {
            if Some(index) == first_deleted {
                list = list.child(
                    div()
                        .h(px(BROWSER_HEADER_HEIGHT))
                        .flex_none()
                        .px_4()
                        .flex()
                        .items_end()
                        .pb_1()
                        .text_size(px(12.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::muted())
                        .child(t.recently_deleted),
                );
            }
            list = list.child(Self::render_row(index, row, index == browser.selected, cx));
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .key_context(BROWSER_CONTEXT)
            .child(
                div()
                    .flex_none()
                    .mx_3()
                    .mt_1()
                    .mb_1()
                    .px_3()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .rounded_md()
                    .bg(theme::hover())
                    .text_size(px(14.))
                    .child(browser.input.clone()),
            )
            .child(list)
    }

    fn render_row(
        index: usize,
        row: &Row,
        selected: bool,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement {
        let when = row.deleted.then_some(row.note.deleted).flatten();
        let when = when.unwrap_or(row.note.modified);
        let date = lumen_windows::local_time_of(when).map_or_else(String::new, |t| t.to_string());
        let excerpt = row.note.excerpt();
        let subtitle = if excerpt.is_empty() {
            date
        } else {
            format!("{date} · {excerpt}")
        };
        let row_value = row.clone();
        div()
            .id(("note", index))
            .h(px(ROW_HEIGHT))
            .flex_none()
            .mx_2()
            .px_3()
            .flex()
            .flex_col()
            .justify_center()
            .rounded_md()
            .when(selected, |d| d.bg(theme::selected()))
            .when(!selected, |d| d.hover(|d| d.bg(theme::hover())))
            .child(
                div()
                    .text_size(px(14.))
                    .truncate()
                    .when(row.deleted, |d| d.text_color(theme::muted()))
                    .child(row.note.display_title()),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme::muted())
                    .truncate()
                    .child(subtitle),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_row(&row_value, window, cx);
            }))
    }
}

/// Dragging the header or the footer moves the window.
fn drag_area(area: gpui::Div) -> gpui::Div {
    area.window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

impl Render for NotesWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let body = match &self.browser {
            Some(browser) => Self::render_browser(browser, cx).into_any_element(),
            None => div()
                .flex_1()
                .min_h_0()
                .pl_5()
                .pr_4()
                .pt_1()
                .pb_2()
                .child(self.editor.clone())
                .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::new_note))
            .on_action(cx.listener(Self::browse))
            .on_action(cx.listener(Self::on_close))
            .on_action(cx.listener(Self::delete_note))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::open_selected))
            .bg(theme::background())
            .text_color(theme::text())
            .font_family(theme::FONT_FAMILY)
            .child(self.render_header(cx))
            .child(body)
            .child(self.render_footer(cx))
    }
}
