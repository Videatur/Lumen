//! The notes window: one note at a time, written in Markdown, in a window
//! that floats above the others (like Raycast Notes). Its global shortcut
//! opens a new note (holding the text selected in the program in front,
//! beside the mouse pointer) and hides the window when it is in front; the
//! launcher opens it too ("Create a note", a note found by its title).
//!
//! <kbd>Ctrl</kbd>+<kbd>N</kbd> starts a new note, <kbd>Ctrl</kbd>+<kbd>P</kbd>
//! lists the notes (and the recently deleted ones) to open, restore or
//! delete one. Notes are saved as they are typed.

use std::time::{Duration, Instant};

use gpui::{
    Action, App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, KeyBinding,
    MouseButton, ScrollHandle, SharedString, Subscription, Task, Window,
    WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowKind, WindowOptions,
    actions, div, point, prelude::*, px, size,
};
use lumen_core::notes::markdown::Block;
use lumen_core::notes::{self, Note, WindowGeometry};
use lumen_core::window_position::{self, PixelRect, Placement};
use lumen_core::{Config, i18n, matcher};

use super::note_editor::{self, EditorChanged, NoteEditor};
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
/// The formatting toolbar, in place of the footer while a note is open.
const TOOLBAR_HEIGHT: f32 = 40.;
const BUTTON_SIZE: f32 = 28.;
/// The icon font of Windows 11.
const ICON_FONT: &str = "Segoe Fluent Icons";
const ROW_HEIGHT: f32 = 44.;
const BROWSER_HEADER_HEIGHT: f32 = 28.;
/// Pause in typing before the note is written to disk.
const SAVE_DELAY: Duration = Duration::from_millis(400);
/// Pause after a move or resize before the window's place is written.
const GEOMETRY_DELAY: Duration = Duration::from_millis(500);
/// After the window is put beside the pointer, moves are its own for this
/// long, and not remembered as the user's place for it.
const PLACEMENT_SETTLE: Duration = Duration::from_secs(1);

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
    /// A new note holding this text (selected in another program).
    Text(String),
    /// The note with this id.
    Note(String),
}

/// The notes shortcut: hides the window when it is in front, else opens a
/// new note. With the option `notes.selected_text`, the text selected in
/// the program in front goes into the note, and the window opens beside
/// the mouse pointer.
pub fn on_hotkey(cx: &mut App) {
    let state = cx.global::<AppState>();
    if state.notes.opening || state.notes.capturing {
        return;
    }
    let use_selection = state.config.notes.selected_text;
    if let Some(window) = state.notes.window {
        let closed = window.update(cx, |view, window, cx| {
            let active = window.is_window_active();
            if active {
                view.close(window, cx);
            }
            active
        });
        if matches!(closed, Ok(true)) {
            return;
        }
    }
    if !use_selection {
        open(Target::New, cx);
        return;
    }
    // Where the pointer is now, not once the program has answered.
    let pointer = lumen_windows::pointer_position();
    cx.global_mut::<AppState>().notes.capturing = true;
    let (tx, rx) = futures::channel::oneshot::channel();
    // Its own thread: UI Automation and the copy may wait on the program.
    let spawned = std::thread::Builder::new()
        .name("selected-text".into())
        .spawn(move || {
            let _ = tx.send(lumen_windows::selected_text());
        });
    if let Err(err) = spawned {
        log::warn!("cannot read the selected text: {err}");
    }
    cx.spawn(async move |cx| {
        let selected = rx.await.ok().flatten();
        let text = selected.as_deref().and_then(notes::selection_text);
        cx.update(|cx| {
            cx.global_mut::<AppState>().notes.capturing = false;
            match text {
                Some(text) => open_at(Target::Text(text), pointer, cx),
                None => open(Target::New, cx),
            }
        });
    })
    .detach();
}

/// Shows the notes window on `target`.
pub fn open(target: Target, cx: &mut App) {
    open_at(target, None, cx);
}

/// Shows the notes window on `target`, beside the mouse pointer at
/// `pointer` (physical pixels) if given, else where it is or was.
fn open_at(target: Target, pointer: Option<(i32, i32)>, cx: &mut App) {
    super::refresh_theme(cx);
    let notes = &mut cx.global_mut::<AppState>().notes;
    if notes.opening {
        notes.pending = Some(target);
        return;
    }
    if let Some(window) = notes.window {
        let shown = window.update(cx, |view, window, cx| {
            view.show(&target, window, cx);
            if let Some(pointer) = pointer {
                view.move_beside(pointer, window);
            }
            window.activate_window();
        });
        if shown.is_ok() {
            return;
        }
    }
    cx.global_mut::<AppState>().notes.opening = true;
    let beside = pointer.and_then(|pointer| {
        let size = saved_geometry().map_or((DEFAULT_WIDTH, DEFAULT_HEIGHT), |g| {
            (g.width.max(MIN_WIDTH), g.height.max(MIN_HEIGHT))
        });
        beside_pointer(pointer, size)
    });
    let (bounds, display_id) = match &beside {
        Some((placement, _)) => placement_bounds(placement, cx),
        None => initial_bounds(cx),
    };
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
                            // Exactly there, in physical pixels.
                            if let Some((placement, work)) = beside {
                                view.mark_placed();
                                let at = placement.position;
                                lumen_windows::move_window_into(hwnd, at.x, at.y, work);
                            }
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

/// Where the user last left the window.
fn saved_geometry() -> Option<WindowGeometry> {
    Config::notes_window_path()
        .as_deref()
        .and_then(WindowGeometry::load)
}

/// Where a window of `width` × `height` logical pixels goes beside the
/// pointer, and the work area of that pointer's monitor.
fn beside_pointer(
    (x, y): (i32, i32),
    (width, height): (f32, f32),
) -> Option<(Placement, PixelRect)> {
    let monitors = lumen_windows::monitors();
    let work = window_position::monitor_at(x, y, &monitors)?.work_area;
    let placement = window_position::beside_pointer(x, y, width, height, &monitors)?;
    Some((placement, work))
}

/// The bounds of a new window at `placement`, in the logical pixels of its
/// display (physical pixels divided by that display's scale).
fn placement_bounds(
    placement: &Placement,
    cx: &App,
) -> (Bounds<gpui::Pixels>, Option<gpui::DisplayId>) {
    let size = saved_geometry().map_or(size(px(DEFAULT_WIDTH), px(DEFAULT_HEIGHT)), |g| {
        size(px(g.width.max(MIN_WIDTH)), px(g.height.max(MIN_HEIGHT)))
    });
    #[allow(clippy::cast_precision_loss, reason = "screen coordinates")]
    let origin = point(
        px(placement.position.x as f32 / placement.scale),
        px(placement.position.y as f32 / placement.scale),
    );
    let display = gpui::DisplayId::new(placement.monitor);
    let known = cx.displays().iter().any(|d| d.id() == display);
    (Bounds::new(origin, size), known.then_some(display))
}

/// Where the window was last, if that is still on a display; else the
/// centre of the primary display. GPUI's logical pixels are per display
/// (physical pixels divided by its scale), so the display goes with them.
fn initial_bounds(cx: &App) -> (Bounds<gpui::Pixels>, Option<gpui::DisplayId>) {
    if let Some(g) = saved_geometry() {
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
    /// When the window was last put beside the pointer: its own moves
    /// then are not the user's place for it.
    placed_at: Option<Instant>,
    focus: FocusHandle,
    /// The heading levels, opened from the toolbar.
    heading_menu: bool,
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
            // The toolbar shows the block the cursor is in.
            cx.observe(&editor, |_, _, cx| cx.notify()),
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
            placed_at: None,
            focus: cx.focus_handle(),
            heading_menu: false,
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
            Target::New | Target::Text(_) => None,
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
        if let Target::Text(text) = target {
            self.editor
                .update(cx, |editor, cx| editor.set_text(text, cx));
            self.dirty = true;
            self.flush(cx);
        }
        cx.notify();
    }

    /// The window is about to be put beside the pointer.
    fn mark_placed(&mut self) {
        self.placed_at = Some(Instant::now());
        // A move to remember before this one is forgotten with it.
        self.geometry_task = None;
    }

    /// Moves the open window beside the pointer at `pointer`.
    fn move_beside(&mut self, pointer: (i32, i32), window: &Window) {
        let Some(hwnd) = super::raw_hwnd(window) else {
            return;
        };
        let size = window.bounds().size;
        let Some((placement, work)) =
            beside_pointer(pointer, (size.width.into(), size.height.into()))
        else {
            return;
        };
        self.mark_placed();
        let at = placement.position;
        lumen_windows::move_window_into(hwnd, at.x, at.y, work);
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
        if self
            .placed_at
            .is_some_and(|placed| placed.elapsed() < PLACEMENT_SETTLE)
        {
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
        if self.heading_menu {
            self.heading_menu = false;
            cx.notify();
            return;
        }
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

    /// Runs a formatting command in the editor, as its shortcut would.
    fn format(&mut self, action: &dyn Action, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.heading_menu = false;
        let focus = self.editor.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        window.dispatch_action(action.boxed_clone(), cx);
        cx.notify();
    }

    /// One row: the formatting buttons on the left, the word count on the
    /// right, like Raycast Notes. The space between them drags the window.
    fn render_toolbar(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = notes::format_text();
        let block = self.editor.read(cx).current_block();
        let heading = matches!(block, Block::Heading(_));
        let buttons = toolbar_buttons(t, block);
        let heading_button = button(
            "format-heading",
            &Icon::Text("H", Look::Bold),
            t.heading,
            "Ctrl+Alt+1/2/3",
            heading || self.heading_menu,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.heading_menu = !this.heading_menu;
            cx.notify();
        }));
        let mut row = div()
            .h(px(TOOLBAR_HEIGHT))
            .flex_none()
            .pl_2()
            .flex()
            .items_center()
            .gap_0p5()
            .border_t_1()
            .border_color(theme::divider())
            .child(heading_button);
        for (index, b) in buttons.into_iter().enumerate() {
            let action = b.action;
            row = row.child(
                button(("format", index), &b.icon, b.label, b.keys, b.active).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.format(action.as_ref(), window, cx);
                    }),
                ),
            );
        }
        row.child(drag_area(div()).flex_1().h_full()).child(
            drag_area(div())
                .h_full()
                .flex()
                .items_center()
                .pr_4()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(self.word_count(cx)),
        )
    }

    /// The heading levels, above the toolbar's heading button.
    fn render_heading_menu(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = notes::format_text();
        let current = self.editor.read(cx).current_block();
        let levels: [(String, &str, Block, Box<dyn Action>); 4] = [
            (
                i18n::fill(t.heading_n, 1),
                "Ctrl+Alt+1",
                Block::Heading(1),
                Box::new(note_editor::Heading1),
            ),
            (
                i18n::fill(t.heading_n, 2),
                "Ctrl+Alt+2",
                Block::Heading(2),
                Box::new(note_editor::Heading2),
            ),
            (
                i18n::fill(t.heading_n, 3),
                "Ctrl+Alt+3",
                Block::Heading(3),
                Box::new(note_editor::Heading3),
            ),
            (
                t.paragraph.to_owned(),
                "Ctrl+Alt+0",
                Block::Paragraph,
                Box::new(note_editor::Paragraph),
            ),
        ];
        let mut menu = div()
            .absolute()
            .left(px(8.))
            .bottom(px(TOOLBAR_HEIGHT + 4.))
            .w(px(220.))
            .p_1()
            .flex()
            .flex_col()
            .rounded_lg()
            .border_1()
            .border_color(theme::divider())
            .bg(popup_background())
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.heading_menu = false;
                cx.notify();
            }));
        for (index, (label, keys, block, action)) in levels.into_iter().enumerate() {
            let size = match block {
                Block::Heading(1) => 17.,
                Block::Heading(2) => 15.5,
                Block::Heading(_) => 14.5,
                _ => 13.5,
            };
            menu = menu.child(
                div()
                    .id(("heading-level", index))
                    .h(px(32.))
                    .px_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .rounded_md()
                    .when(block == current, |d| d.bg(theme::selected()))
                    .hover(|d| d.bg(theme::hover()))
                    .child(
                        div()
                            .text_size(px(size))
                            .when(block != Block::Paragraph, |d| {
                                d.font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme::muted())
                            .child(keys),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.format(action.as_ref(), window, cx);
                    })),
            );
        }
        menu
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
            .relative()
            .child(self.render_header(cx))
            .child(body)
            .map(|d| {
                if self.browser.is_some() {
                    d.child(self.render_footer(cx).into_any_element())
                } else {
                    d.child(self.render_toolbar(cx).into_any_element())
                }
            })
            .when(self.heading_menu && self.browser.is_none(), |d| {
                d.child(self.render_heading_menu(cx))
            })
    }
}

/// A formatting button of the toolbar.
struct ToolButton {
    icon: Icon,
    label: &'static str,
    keys: &'static str,
    /// The cursor is in the block the button makes.
    active: bool,
    action: Box<dyn Action>,
}

/// The toolbar's buttons after the heading one, in Raycast's order.
fn toolbar_buttons(t: &'static notes::FormatText, block: Block) -> [ToolButton; 10] {
    [
        ToolButton {
            icon: Icon::Text("B", Look::Bold),
            label: t.bold,
            keys: "Ctrl+B",
            active: false,
            action: Box::new(note_editor::Bold),
        },
        ToolButton {
            icon: Icon::Text("I", Look::Italic),
            label: t.italic,
            keys: "Ctrl+I",
            active: false,
            action: Box::new(note_editor::Italic),
        },
        ToolButton {
            icon: Icon::Text("S", Look::Struck),
            label: t.strikethrough,
            keys: "Ctrl+Shift+S",
            active: false,
            action: Box::new(note_editor::Strikethrough),
        },
        ToolButton {
            icon: Icon::Glyph('\u{E943}'),
            label: t.code,
            keys: "Ctrl+E",
            active: false,
            action: Box::new(note_editor::InlineCode),
        },
        ToolButton {
            icon: Icon::Glyph('\u{E71B}'),
            label: t.link,
            keys: "Ctrl+L",
            active: false,
            action: Box::new(note_editor::Link),
        },
        ToolButton {
            icon: Icon::Text("{ }", Look::Code),
            label: t.code_block,
            keys: "Ctrl+Alt+C",
            active: matches!(block, Block::Code | Block::Fence),
            action: Box::new(note_editor::CodeBlock),
        },
        ToolButton {
            icon: Icon::Text("1.", Look::Bold),
            label: t.ordered_list,
            keys: "Ctrl+Shift+7",
            active: matches!(block, Block::Ordered(_)),
            action: Box::new(note_editor::OrderedList),
        },
        ToolButton {
            icon: Icon::Glyph('\u{E8FD}'),
            label: t.bullet_list,
            keys: "Ctrl+Shift+8",
            active: block == Block::Bullet,
            action: Box::new(note_editor::BulletList),
        },
        ToolButton {
            icon: Icon::Glyph('\u{E9D5}'),
            label: t.task_list,
            keys: "Ctrl+Shift+9",
            active: matches!(block, Block::Task { .. }),
            action: Box::new(note_editor::TaskList),
        },
        ToolButton {
            icon: Icon::Glyph('\u{E9B2}'),
            label: t.quote,
            keys: "Ctrl+Shift+B",
            active: block == Block::Quote,
            action: Box::new(note_editor::Quote),
        },
    ]
}

/// How a toolbar button draws its icon.
enum Icon {
    /// A glyph of the Windows icon font.
    Glyph(char),
    /// Letters, styled like what the button does.
    Text(&'static str, Look),
}

#[derive(Clone, Copy)]
enum Look {
    Bold,
    Italic,
    Struck,
    Code,
}

/// A square toolbar button with a tooltip: its name and its shortcut.
fn button(
    id: impl Into<gpui::ElementId>,
    icon: &Icon,
    label: &str,
    keys: &'static str,
    active: bool,
) -> gpui::Stateful<gpui::Div> {
    let face = match icon {
        Icon::Glyph(glyph) => div()
            .font_family(ICON_FONT)
            .text_size(px(14.))
            .child(glyph.to_string()),
        Icon::Text(text, look) => {
            let face = div().text_size(px(14.)).child(*text);
            match look {
                Look::Bold => face.font_weight(gpui::FontWeight::BOLD),
                Look::Italic => face
                    .italic()
                    .font_family("Georgia")
                    .font_weight(gpui::FontWeight::BOLD),
                Look::Struck => face.line_through(),
                Look::Code => face
                    .font_family(theme::CODE_FONT_FAMILY)
                    .text_size(px(12.5)),
            }
        }
    };
    let label: SharedString = label.to_owned().into();
    div()
        .id(id)
        .size(px(BUTTON_SIZE))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_color(if active {
            theme::accent()
        } else {
            theme::muted()
        })
        .when(active, |d| d.bg(theme::selected()))
        .hover(|d| d.bg(theme::hover()).text_color(theme::text()))
        .child(face)
        .tooltip(move |_, cx| {
            let tip = Tooltip {
                label: label.clone(),
                keys,
            };
            cx.new(|_| tip).into()
        })
}

/// The tooltip of a toolbar button.
struct Tooltip {
    label: SharedString,
    keys: &'static str,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .mb_1()
            .px_2()
            .py_1()
            .flex()
            .items_center()
            .gap_2()
            .rounded_md()
            .border_1()
            .border_color(theme::divider())
            .bg(popup_background())
            .font_family(theme::FONT_FAMILY)
            .text_size(px(12.))
            .text_color(theme::text())
            .child(self.label.clone())
            .child(div().text_color(theme::muted()).child(self.keys))
    }
}

/// Behind menus and tooltips: opaque, a little lighter than the window.
fn popup_background() -> gpui::Rgba {
    gpui::rgb(0x2b_2b_2b)
}
