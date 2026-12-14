//! The timers window: timers, a stopwatch and alarms, in a window that
//! floats above the others like the notes. Timers and alarms keep going
//! while it is closed; when one ends or rings, the window appears on its
//! own with a system sound until it is stopped (or snoozed).
//!
//! <kbd>Ctrl</kbd>+<kbd>Tab</kbd> (or <kbd>Ctrl</kbd>+<kbd>1</kbd>…<kbd>3</kbd>)
//! changes page; each page lists its keys in the footer.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, ClickEvent, Context, Entity, FocusHandle, Focusable, KeyBinding,
    MouseButton, ScrollHandle, SharedString, Subscription, Task, Window,
    WindowBackgroundAppearance, WindowBounds, WindowControlArea, WindowKind, WindowOptions,
    actions, div, point, prelude::*, px, relative, size,
};
use lumen_core::notes::WindowGeometry;
use lumen_core::timers::{self, Ring, Tab, TimeZone, query};
use lumen_core::{Config, TimerCommand, i18n};

use super::text_input::{TextChanged, TextInput};
use super::theme;
use crate::state::AppState;

actions!(
    timers,
    [
        CloseTimers,
        NextTab,
        PreviousTab,
        ShowTimers,
        ShowStopwatch,
        ShowAlarms,
        Submit,
        SelectNext,
        SelectPrevious,
        ToggleSelected,
        DeleteSelected,
        RestartSelected,
        ToggleStopwatch,
        Lap,
        ResetStopwatch,
        Dismiss,
        Snooze
    ]
);

const CONTEXT: &str = "TimersWindow";
/// The timer and alarm pages: their field has the focus.
const LIST_CONTEXT: &str = "TimersList";
const STOPWATCH_CONTEXT: &str = "TimersStopwatch";
const RING_CONTEXT: &str = "TimersRing";
const DEFAULT_WIDTH: f32 = 400.;
const DEFAULT_HEIGHT: f32 = 500.;
const MIN_WIDTH: f32 = 320.;
const MIN_HEIGHT: f32 = 320.;
/// The window opened only to show what rings: just the ring and its buttons.
const RING_WIDTH: f32 = 340.;
const RING_HEIGHT: f32 = 280.;
/// One more line under the time, for the label.
const RING_LABEL_HEIGHT: f32 = 26.;
const HEADER_HEIGHT: f32 = 46.;
const FOOTER_HEIGHT: f32 = 30.;
/// Lengths offered as one-click timers, in minutes.
const PRESETS: [i64; 7] = [1, 3, 5, 10, 15, 25, 60];
/// The sound stops on its own after this; the window stays.
const RING_SOUND_LIMIT: Duration = Duration::from_secs(120);
/// Pause after a move or resize before the window's place is written.
const GEOMETRY_DELAY: Duration = Duration::from_millis(500);
/// The longest wait before the next look at the clock: timers keep to
/// the wall clock even after the PC slept.
const LONGEST_WAIT_MS: i64 = 30_000;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", CloseTimers, Some(CONTEXT)),
        KeyBinding::new("ctrl-w", CloseTimers, Some(CONTEXT)),
        KeyBinding::new("ctrl-tab", NextTab, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, Some(CONTEXT)),
        KeyBinding::new("ctrl-1", ShowTimers, Some(CONTEXT)),
        KeyBinding::new("ctrl-2", ShowStopwatch, Some(CONTEXT)),
        KeyBinding::new("ctrl-3", ShowAlarms, Some(CONTEXT)),
        KeyBinding::new("enter", Submit, Some(LIST_CONTEXT)),
        KeyBinding::new("down", SelectNext, Some(LIST_CONTEXT)),
        KeyBinding::new("up", SelectPrevious, Some(LIST_CONTEXT)),
        KeyBinding::new("ctrl-space", ToggleSelected, Some(LIST_CONTEXT)),
        KeyBinding::new("ctrl-shift-delete", DeleteSelected, Some(LIST_CONTEXT)),
        KeyBinding::new("ctrl-r", RestartSelected, Some(LIST_CONTEXT)),
        KeyBinding::new("space", ToggleStopwatch, Some(STOPWATCH_CONTEXT)),
        KeyBinding::new("enter", Lap, Some(STOPWATCH_CONTEXT)),
        KeyBinding::new("backspace", ResetStopwatch, Some(STOPWATCH_CONTEXT)),
        KeyBinding::new("enter", Dismiss, Some(RING_CONTEXT)),
        KeyBinding::new("escape", Dismiss, Some(RING_CONTEXT)),
        KeyBinding::new("s", Snooze, Some(RING_CONTEXT)),
    ]);
}

/// What the window shows when it opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A page.
    Tab(Tab),
    /// The page shown last.
    Last,
    /// What ended or rang.
    Rings,
}

/// The timers, the stopwatch, the alarms and their window.
pub struct Timers {
    pub board: timers::Board,
    /// `timers.json`; `None` without a configuration folder.
    path: Option<std::path::PathBuf>,
    pub window: Option<gpui::WindowHandle<TimersWindow>>,
    /// The window is being created.
    opening: bool,
    /// What to show once the window being created is ready.
    pending: Option<Target>,
    /// What ended or rang and is not stopped yet, oldest first.
    pub rings: Vec<Ring>,
    /// The page shown last.
    last_tab: Tab,
    /// Wakes up when the next timer ends or alarm rings.
    scheduler: Option<Task<()>>,
    /// Stops the sound after [`RING_SOUND_LIMIT`].
    sound_limit: Option<Task<()>>,
    /// Generation of the last board written to disk.
    saved_generation: Arc<Mutex<u64>>,
    generation: u64,
    /// Keeps the timers shortcut registered; replaced when it is changed.
    pub hotkey: Option<lumen_windows::HotkeyListener>,
    /// Where presses of the timers shortcut are sent.
    pub hotkey_tx: futures::channel::mpsc::UnboundedSender<()>,
}

impl Timers {
    /// Reads `timers.json` (empty if missing).
    pub fn load(hotkey_tx: futures::channel::mpsc::UnboundedSender<()>) -> Self {
        let path = Config::timers_path();
        Self {
            board: path.as_deref().map_or_default(timers::Board::load),
            path,
            window: None,
            opening: false,
            pending: None,
            rings: Vec::new(),
            last_tab: Tab::Timer,
            scheduler: None,
            sound_limit: None,
            saved_generation: Arc::default(),
            generation: 0,
            hotkey: None,
            hotkey_tx,
        }
    }

    /// Registers the timers shortcut of `config`, if there is one.
    pub fn listen(&mut self, config: &Config) -> Result<(), crate::state::ApplyError> {
        self.hotkey = None;
        let Some(parsed) = config.timers.parsed_hotkey() else {
            return Ok(());
        };
        let hotkey = parsed.map_err(|_| crate::state::ApplyError::HotkeyUnavailable)?;
        match crate::state::listen(&hotkey, self.hotkey_tx.clone()) {
            Ok(listener) => {
                self.hotkey = Some(listener);
                Ok(())
            }
            Err(err) => {
                log::error!("{err}");
                Err(crate::state::ApplyError::HotkeyUnavailable)
            }
        }
    }
}

fn state(cx: &App) -> &Timers {
    &cx.global::<AppState>().timers
}

fn state_mut(cx: &mut App) -> &mut Timers {
    &mut cx.global_mut::<AppState>().timers
}

/// Starts watching the clock: call once at startup. What ended while
/// `Lumen` was not running rings now (alarms only within the hour).
pub fn start(cx: &mut App) {
    fire_due(cx);
}

/// A command of the launcher: open a page, start a timer, set an alarm.
pub fn run(command: TimerCommand, cx: &mut App) {
    let now = timers::now_ms();
    match command {
        TimerCommand::Open(tab) => open(Target::Tab(tab), cx),
        TimerCommand::StartTimer { duration_ms, label } => {
            state_mut(cx).board.add_timer(duration_ms, &label, now);
            changed(cx);
        }
        TimerCommand::SetAlarm {
            hour,
            minute,
            label,
        } => {
            state_mut(cx)
                .board
                .add_alarm(hour, minute, &label, now, &TimeZone::system());
            changed(cx);
        }
    }
}

/// After a change of the board: save it, watch the clock for the next
/// event and redraw the window.
fn changed(cx: &mut App) {
    save(cx);
    schedule(cx);
    if let Some(window) = state(cx).window {
        let _ = window.update(cx, |_, _, cx| cx.notify());
    }
}

/// Writes `timers.json` on a background thread.
fn save(cx: &mut App) {
    let timers = state_mut(cx);
    let Some(path) = timers.path.clone() else {
        return;
    };
    timers.generation += 1;
    let generation = timers.generation;
    let saved = timers.saved_generation.clone();
    let board = timers.board.clone();
    cx.background_executor()
        .spawn(async move {
            let mut saved = saved.lock().unwrap_or_else(PoisonError::into_inner);
            if *saved > generation {
                return; // a newer board is already on disk
            }
            if let Err(err) = board.save(&path) {
                log::error!("cannot save the timers: {err}");
            }
            *saved = generation;
        })
        .detach();
}

/// Wakes up when the next timer ends or alarm rings (at the latest in
/// [`LONGEST_WAIT_MS`], to follow the wall clock).
fn schedule(cx: &mut App) {
    let Some(next) = state(cx).board.next_due() else {
        state_mut(cx).scheduler = None;
        return;
    };
    let wait = (next - timers::now_ms()).clamp(0, LONGEST_WAIT_MS);
    let wait = Duration::from_millis(wait.unsigned_abs());
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(fire_due);
    });
    state_mut(cx).scheduler = Some(task);
}

/// Rings what is due, then waits for the next one.
fn fire_due(cx: &mut App) {
    let rings = state_mut(cx)
        .board
        .take_due(timers::now_ms(), &TimeZone::system());
    if rings.is_empty() {
        schedule(cx);
        return;
    }
    log::info!("timers: {} ringing", rings.len());
    state_mut(cx).rings.extend(rings);
    save(cx);
    schedule(cx);
    play(cx);
    open(Target::Rings, cx);
}

/// Plays the sound of the settings until the rings are stopped, for at
/// most [`RING_SOUND_LIMIT`].
fn play(cx: &mut App) {
    let sound = cx.global::<AppState>().config.timers.sound.clone();
    lumen_windows::play_sound(&sound, true);
    let limit = cx.spawn(async move |cx| {
        cx.background_executor().timer(RING_SOUND_LIMIT).await;
        cx.update(|_| lumen_windows::stop_sound());
    });
    state_mut(cx).sound_limit = Some(limit);
}

fn stop_ringing(cx: &mut App) {
    lumen_windows::stop_sound();
    state_mut(cx).sound_limit = None;
}

/// Plays the chosen sound once, when it is changed in the settings.
pub fn preview_sound(cx: &mut App) {
    if state(cx).rings.is_empty() {
        let sound = cx.global::<AppState>().config.timers.sound.clone();
        lumen_windows::play_sound(&sound, false);
    }
}

/// Shows the window, or closes it if it has the focus (the shortcut).
pub fn toggle(cx: &mut App) {
    if state(cx).opening {
        return;
    }
    if let Some(window) = state(cx).window {
        let closed = window.update(cx, |view, window, cx| {
            if window.is_window_active() {
                let _ = view;
                TimersWindow::close(window, cx);
            } else {
                window.activate_window();
                view.focus_page(window, cx);
            }
        });
        if closed.is_ok() {
            return;
        }
    }
    open(Target::Last, cx);
}

/// Shows the window on `target`.
pub fn open(target: Target, cx: &mut App) {
    super::refresh_theme(cx);
    let timers = state_mut(cx);
    if timers.opening {
        // A ring wins over a page asked for at the same time.
        if timers.pending != Some(Target::Rings) {
            timers.pending = Some(target);
        }
        return;
    }
    if let Some(window) = timers.window {
        let shown = window.update(cx, |view, window, cx| {
            view.show(target, window, cx);
            window.activate_window();
        });
        if shown.is_ok() {
            return;
        }
    }
    state_mut(cx).opening = true;
    let (bounds, display_id) = initial_bounds(target, cx);
    let min_size = if target == Target::Rings {
        bounds.size
    } else {
        size(px(MIN_WIDTH), px(MIN_HEIGHT))
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        titlebar: None,
        kind: WindowKind::Normal,
        // Shown once it is a tool window, like the notes.
        show: false,
        focus: true,
        is_movable: true,
        is_resizable: true,
        is_minimizable: false,
        window_min_size: Some(min_size),
        window_background: WindowBackgroundAppearance::Blurred,
        app_id: Some("Lumen".to_owned()),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        cx.new(|cx| TimersWindow::new(target, window, cx))
    });
    cx.spawn(async move |cx| {
        let result = opening.await;
        cx.update(|cx| {
            let timers = state_mut(cx);
            timers.opening = false;
            let pending = timers.pending.take();
            match result {
                Ok(handle) => {
                    timers.window = Some(handle);
                    let _ = handle.update(cx, |view, window, cx| {
                        if let Some(target) = pending {
                            view.show(target, window, cx);
                        }
                        if let Some(hwnd) = super::raw_hwnd(window) {
                            lumen_windows::make_floating(hwnd, TimersWindow::on_top(cx));
                        }
                        window.activate_window();
                        view.focus_page(window, cx);
                    });
                }
                Err(err) => log::error!("cannot open the timers window: {err:#}"),
            }
        });
    })
    .detach();
}

/// Puts the open window above the others, or back among them.
pub fn apply_always_on_top(cx: &mut App) {
    if let Some(window) = state(cx).window {
        let _ = window.update(cx, |_, window, cx| {
            if let Some(hwnd) = super::raw_hwnd(window) {
                lumen_windows::set_always_on_top(hwnd, TimersWindow::on_top(cx));
            }
        });
    }
}

/// Where the window was last, if that is still on a display; else the
/// top right of the primary display.
///
/// Opened only for a ring, the window is just big enough for it, in the
/// top-right corner of where the window was.
fn initial_bounds(target: Target, cx: &App) -> (Bounds<gpui::Pixels>, Option<gpui::DisplayId>) {
    let ring_size = (target == Target::Rings).then(|| {
        let label = state(cx)
            .rings
            .first()
            .is_some_and(|r| !r.label().is_empty());
        size(
            px(RING_WIDTH),
            px(RING_HEIGHT + if label { RING_LABEL_HEIGHT } else { 0. }),
        )
    });
    let saved = Config::timers_window_path()
        .as_deref()
        .and_then(WindowGeometry::load);
    if let Some(g) = saved {
        let full = size(px(g.width.max(MIN_WIDTH)), px(g.height.max(MIN_HEIGHT)));
        let window_size = ring_size.unwrap_or(full);
        let bounds = Bounds::new(
            point(px(g.x) + full.width - window_size.width, px(g.y)),
            window_size,
        );
        let grab = point(
            bounds.origin.x + px(40.),
            bounds.origin.y + px(HEADER_HEIGHT / 2.),
        );
        if let Some(display) = cx.displays().iter().find(|d| d.bounds().contains(&grab)) {
            return (bounds, Some(display.id()));
        }
    }
    let window_size = ring_size.unwrap_or_else(|| size(px(DEFAULT_WIDTH), px(DEFAULT_HEIGHT)));
    let bounds = match cx.primary_display() {
        Some(display) => {
            let area = display.bounds();
            Bounds::new(
                point(
                    area.origin.x + area.size.width - window_size.width - px(48.),
                    area.origin.y + px(48.),
                ),
                window_size,
            )
        }
        None => Bounds::centered(None, window_size, cx),
    };
    (bounds, None)
}

pub struct TimersWindow {
    tab: Tab,
    timer_input: Entity<TextInput>,
    alarm_input: Entity<TextInput>,
    /// The selected row of the page's list.
    selected: usize,
    /// The field's text is neither a length nor a time.
    not_understood: bool,
    /// Opened by a ring: closes when the last one is stopped.
    opened_for_ring: bool,
    scroll: ScrollHandle,
    focus: FocusHandle,
    /// The stopwatch page and the rings take the keys here.
    body_focus: FocusHandle,
    geometry_task: Option<Task<()>>,
    _tick: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for TimersWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TimersWindow {
    fn new(target: Target, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let t = timers::text();
        let timer_input = cx.new(|cx| TextInput::new(t.new_timer, cx).compact());
        let alarm_input = cx.new(|cx| TextInput::new(t.new_alarm, cx).compact());
        let clear_error =
            |this: &mut Self, _: Entity<TextInput>, _: &TextChanged, cx: &mut Context<'_, Self>| {
                if std::mem::take(&mut this.not_understood) {
                    cx.notify();
                }
            };
        let subscriptions = vec![
            cx.subscribe(&timer_input, clear_error),
            cx.subscribe(&alarm_input, clear_error),
            cx.observe_window_bounds(window, |this, window, cx| {
                this.schedule_geometry_save(window, cx);
            }),
        ];
        // Alt+F4 and the like stop what rings, too.
        window.on_window_should_close(cx, |_, cx| {
            if !state(cx).rings.is_empty() {
                state_mut(cx).rings.clear();
                stop_ringing(cx);
            }
            true
        });
        let tick = cx.spawn(async move |this, cx| {
            loop {
                let interval = this
                    .read_with(cx, TimersWindow::redraw_interval)
                    .unwrap_or(Duration::from_secs(1));
                cx.background_executor().timer(interval).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        let mut this = Self {
            tab: state(cx).last_tab,
            timer_input,
            alarm_input,
            selected: 0,
            not_understood: false,
            opened_for_ring: target == Target::Rings,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            body_focus: cx.focus_handle(),
            geometry_task: None,
            _tick: tick,
            _subscriptions: subscriptions,
        };
        this.show(target, window, cx);
        this
    }

    /// How often the time on screen changes.
    fn redraw_interval(&self, cx: &App) -> Duration {
        let board = &state(cx).board;
        if self.tab == Tab::Stopwatch && board.stopwatch.is_running() {
            Duration::from_millis(40)
        } else if board.is_counting() {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(1)
        }
    }

    /// Above the others while something rings, else as in the settings.
    fn on_top(cx: &App) -> bool {
        !state(cx).rings.is_empty() || cx.global::<AppState>().config.timers.always_on_top
    }

    fn show(&mut self, target: Target, window: &mut Window, cx: &mut Context<'_, Self>) {
        match target {
            Target::Tab(tab) => self.set_tab(tab, window, cx),
            Target::Last => self.focus_page(window, cx),
            Target::Rings => {
                if let Some(hwnd) = super::raw_hwnd(window) {
                    lumen_windows::set_always_on_top(hwnd, true);
                }
                self.focus_page(window, cx);
            }
        }
        cx.notify();
    }

    fn set_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.selected = 0;
            self.not_understood = false;
            state_mut(cx).last_tab = tab;
        }
        self.focus_page(window, cx);
        cx.notify();
    }

    /// The field of the page, or the page itself (stopwatch, rings).
    fn focus_page(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let handle = if state(cx).rings.is_empty() {
            match self.tab {
                Tab::Timer => self.timer_input.focus_handle(cx),
                Tab::Alarm => self.alarm_input.focus_handle(cx),
                Tab::Stopwatch => self.body_focus.clone(),
            }
        } else {
            self.body_focus.clone()
        };
        window.focus(&handle, cx);
    }

    /// Closes the window, stopping what rings.
    fn close(window: &mut Window, cx: &mut App) {
        if !state(cx).rings.is_empty() {
            state_mut(cx).rings.clear();
            stop_ringing(cx);
        }
        window.remove_window();
    }

    fn schedule_geometry_save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let bounds = window.bounds();
        // The small ring window keeps the place of the full one.
        if self.opened_for_ring || window.is_maximized() || window.is_fullscreen() {
            return;
        }
        self.geometry_task = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(GEOMETRY_DELAY).await;
            let Some(path) = Config::timers_window_path() else {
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
                        log::warn!("cannot save the timers window's place: {err}");
                    }
                })
                .await;
        }));
    }

    // Actions.

    #[allow(clippy::unused_self, reason = "an action handler")]
    fn on_close(&mut self, _: &CloseTimers, window: &mut Window, cx: &mut Context<'_, Self>) {
        Self::close(window, cx);
    }

    fn next_tab(&mut self, _: &NextTab, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.set_tab(self.tab.cycle(true), window, cx);
    }

    fn previous_tab(&mut self, _: &PreviousTab, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.set_tab(self.tab.cycle(false), window, cx);
    }

    fn show_timers(&mut self, _: &ShowTimers, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.set_tab(Tab::Timer, window, cx);
    }

    fn show_stopwatch(
        &mut self,
        _: &ShowStopwatch,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.set_tab(Tab::Stopwatch, window, cx);
    }

    fn show_alarms(&mut self, _: &ShowAlarms, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.set_tab(Tab::Alarm, window, cx);
    }

    /// Enter in a field: starts the timer or adds the alarm typed.
    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<'_, Self>) {
        let now = timers::now_ms();
        match self.tab {
            Tab::Timer => {
                let text = self.timer_input.read(cx).text().to_owned();
                if text.trim().is_empty() {
                    return;
                }
                let Some(request) = query::duration_field(&text) else {
                    self.not_understood = true;
                    cx.notify();
                    return;
                };
                state_mut(cx)
                    .board
                    .add_timer(request.duration_ms, &request.label, now);
                self.timer_input.update(cx, TextInput::clear);
                self.selected = state(cx).board.timers.len().saturating_sub(1);
            }
            Tab::Alarm => {
                let text = self.alarm_input.read(cx).text().to_owned();
                if text.trim().is_empty() {
                    return;
                }
                let Some(request) = query::time_field(&text) else {
                    self.not_understood = true;
                    cx.notify();
                    return;
                };
                let id = state_mut(cx).board.add_alarm(
                    request.hour,
                    request.minute,
                    &request.label,
                    now,
                    &TimeZone::system(),
                );
                self.alarm_input.update(cx, TextInput::clear);
                self.selected = state(cx)
                    .board
                    .alarms
                    .iter()
                    .position(|a| a.id == id)
                    .unwrap_or(0);
            }
            Tab::Stopwatch => return,
        }
        self.scroll.scroll_to_item(self.selected);
        changed(cx);
    }

    fn row_count(&self, cx: &App) -> usize {
        let board = &state(cx).board;
        match self.tab {
            Tab::Timer => board.timers.len(),
            Tab::Alarm => board.alarms.len(),
            Tab::Stopwatch => 0,
        }
    }

    /// The id of the selected timer or alarm.
    fn selected_id(&self, cx: &App) -> Option<u64> {
        let board = &state(cx).board;
        match self.tab {
            Tab::Timer => board.timers.get(self.selected).map(|t| t.id),
            Tab::Alarm => board.alarms.get(self.selected).map(|a| a.id),
            Tab::Stopwatch => None,
        }
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.selected + 1 < self.row_count(cx) {
            self.selected += 1;
            self.scroll.scroll_to_item(self.selected);
            cx.notify();
        }
    }

    fn select_previous(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.selected > 0 {
            self.selected -= 1;
            self.scroll.scroll_to_item(self.selected);
            cx.notify();
        }
    }

    fn toggle_selected(&mut self, _: &ToggleSelected, _: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.selected_id(cx) {
            self.toggle(id, cx);
        }
    }

    /// Pauses or resumes a timer; switches an alarm on or off.
    fn toggle(&mut self, id: u64, cx: &mut Context<'_, Self>) {
        let now = timers::now_ms();
        let board = &mut state_mut(cx).board;
        match self.tab {
            Tab::Timer => board.toggle_timer(id, now),
            Tab::Alarm => board.toggle_alarm(id, now, &TimeZone::system()),
            Tab::Stopwatch => return,
        }
        changed(cx);
    }

    fn delete_selected(&mut self, _: &DeleteSelected, _: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(id) = self.selected_id(cx) {
            self.delete(id, cx);
        }
    }

    fn delete(&mut self, id: u64, cx: &mut Context<'_, Self>) {
        let board = &mut state_mut(cx).board;
        match self.tab {
            Tab::Timer => board.remove_timer(id),
            Tab::Alarm => board.remove_alarm(id),
            Tab::Stopwatch => return,
        }
        self.selected = self.selected.min(self.row_count(cx).saturating_sub(1));
        changed(cx);
    }

    fn restart_selected(
        &mut self,
        _: &RestartSelected,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.tab == Tab::Timer
            && let Some(id) = self.selected_id(cx)
        {
            state_mut(cx).board.restart_timer(id, timers::now_ms());
            changed(cx);
        }
    }

    #[allow(clippy::unused_self, reason = "an action handler")]
    fn toggle_stopwatch(
        &mut self,
        _: &ToggleStopwatch,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        state_mut(cx).board.toggle_stopwatch(timers::now_ms());
        save(cx);
        cx.notify();
    }

    fn lap(&mut self, _: &Lap, _: &mut Window, cx: &mut Context<'_, Self>) {
        state_mut(cx).board.lap(timers::now_ms());
        self.scroll.scroll_to_item(0);
        save(cx);
        cx.notify();
    }

    #[allow(clippy::unused_self, reason = "an action handler")]
    fn reset_stopwatch(&mut self, _: &ResetStopwatch, _: &mut Window, cx: &mut Context<'_, Self>) {
        state_mut(cx).board.reset_stopwatch();
        save(cx);
        cx.notify();
    }

    /// Stops the first ring; the window goes back to its page, or closes
    /// if it opened for the rings.
    fn dismiss(&mut self, _: &Dismiss, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.end_ring(window, cx);
    }

    fn end_ring(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let timers = state_mut(cx);
        if timers.rings.is_empty() {
            return;
        }
        timers.rings.remove(0);
        if !timers.rings.is_empty() {
            cx.notify();
            return;
        }
        stop_ringing(cx);
        if self.opened_for_ring {
            window.remove_window();
            return;
        }
        if let Some(hwnd) = super::raw_hwnd(window) {
            lumen_windows::set_always_on_top(hwnd, Self::on_top(cx));
        }
        self.focus_page(window, cx);
        cx.notify();
    }

    /// Snoozes the alarm ringing, or starts the ended timer again.
    fn snooze(&mut self, _: &Snooze, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.again(window, cx);
    }

    fn again(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let now = timers::now_ms();
        let Some(ring) = state(cx).rings.first().cloned() else {
            return;
        };
        let board = &mut state_mut(cx).board;
        match ring {
            Ring::Alarm { id, .. } => board.snooze(id, now),
            Ring::Timer { duration_ms, label } => {
                board.add_timer(duration_ms, &label, now);
            }
        }
        changed(cx);
        self.end_ring(window, cx);
    }

    // Rendering.

    fn render_header(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let ringing = !state(cx).rings.is_empty();
        let mut tabs = div()
            .flex()
            .items_center()
            .gap_1()
            .p(px(3.))
            .rounded_lg()
            .bg(theme::hover());
        for tab in Tab::ALL {
            let active = tab == self.tab;
            tabs = tabs.child(
                div()
                    .id(("tab", tab as usize))
                    .occlude()
                    .px_3()
                    .py(px(3.))
                    .rounded_md()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .when(active, |d| {
                        d.bg(theme::selected())
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .when(!active, |d| {
                        d.text_color(theme::muted())
                            .hover(|d| d.text_color(theme::text()))
                    })
                    .child(tab.title())
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.set_tab(tab, window, cx);
                    })),
            );
        }
        drag_area(div())
            .h(px(HEADER_HEIGHT))
            .flex_none()
            .px_4()
            .flex()
            .items_center()
            .justify_center()
            .when(ringing, |d| {
                d.text_size(px(13.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::muted())
                    .child(timers::text().section)
            })
            .when(!ringing, |d| d.child(tabs))
    }

    fn render_footer(&self, cx: &App) -> impl IntoElement {
        let t = timers::text();
        let timers = state(cx);
        let (left, right): (&str, String) = if timers.rings.is_empty() {
            match self.tab {
                Tab::Timer => (t.footer_timers, String::new()),
                Tab::Stopwatch => (t.footer_stopwatch, String::new()),
                Tab::Alarm => {
                    let now = timers::now_ms();
                    let next = timers
                        .board
                        .alarms
                        .iter()
                        .filter(|a| a.enabled)
                        .filter_map(|a| a.next)
                        .min()
                        .map(|at| i18n::fill(t.rings_in, timers::format_until(at - now)));
                    (t.footer_alarms, next.unwrap_or_default())
                }
            }
        } else {
            let more = timers.rings.len() - 1;
            (
                t.footer_ring,
                if more > 0 {
                    format!("+{more}")
                } else {
                    String::new()
                },
            )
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
            .child(div().truncate().child(SharedString::from(left)))
            .child(div().flex_none().child(right))
    }

    /// The field that adds a timer or an alarm, with presets for timers.
    fn render_field(&self, input: &Entity<TextInput>, cx: &mut Context<'_, Self>) -> gpui::Div {
        let t = timers::text();
        let mut field = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .px_3()
            .pt_1()
            .child(
                div()
                    .px_3()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .rounded_md()
                    .bg(theme::hover())
                    .text_size(px(14.))
                    .child(input.clone()),
            );
        if self.not_understood {
            field = field.child(
                div()
                    .px_1()
                    .text_size(px(12.))
                    .text_color(theme::warning())
                    .child(t.not_understood),
            );
        }
        if self.tab == Tab::Timer {
            let mut presets = div().flex().flex_wrap().gap_1().pt_1();
            for minutes in PRESETS {
                presets = presets.child(
                    chip(
                        ("preset", minutes.unsigned_abs()),
                        timers::format_length(minutes * timers::MINUTE),
                    )
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        state_mut(cx).board.add_timer(
                            minutes * timers::MINUTE,
                            "",
                            timers::now_ms(),
                        );
                        changed(cx);
                    })),
                );
            }
            field = field.child(presets);
        }
        field
    }

    #[allow(clippy::too_many_lines, reason = "one row, read top to bottom")]
    fn render_timers(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = timers::text();
        let now = timers::now_ms();
        let list: Vec<timers::Timer> = state(cx).board.timers.clone();
        let mut rows = div()
            .id("timers-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py_2();
        if list.is_empty() {
            rows = rows.child(empty(t.no_timers));
        }
        for (index, timer) in list.iter().enumerate() {
            let id = timer.id;
            let running = timer.is_running();
            let length = timers::format_length(timer.duration_ms);
            let detail = if timer.label.is_empty() {
                length
            } else {
                format!("{} · {length}", timer.label)
            };
            let progress = timer.progress(now);
            rows =
                rows.child(
                    row(("timer", index), index == self.selected)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(px(26.))
                                                .font_weight(gpui::FontWeight::LIGHT)
                                                .when(!running, |d| d.text_color(theme::muted()))
                                                .child(timers::format_countdown(timer.left(now))),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .text_color(theme::muted())
                                                .truncate()
                                                .child(detail),
                                        ),
                                )
                                .child(
                                    round_button(
                                        ("pause", id),
                                        if running { "⏸" } else { "▶" },
                                        running,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _: &ClickEvent, _, cx| {
                                            this.toggle(id, cx);
                                        },
                                    )),
                                )
                                .child(round_button(("restart", id), "↻", false).on_click(
                                    cx.listener(move |_, _: &ClickEvent, _, cx| {
                                        state_mut(cx).board.restart_timer(id, timers::now_ms());
                                        changed(cx);
                                    }),
                                ))
                                .child(round_button(("delete", id), "✕", false).on_click(
                                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.delete(id, cx);
                                    }),
                                )),
                        )
                        .child(
                            div()
                                .mt_2()
                                .h(px(3.))
                                .w_full()
                                .rounded_full()
                                .bg(theme::divider())
                                .child(div().h_full().w(relative(progress)).rounded_full().bg(
                                    if running {
                                        theme::accent()
                                    } else {
                                        theme::muted()
                                    },
                                )),
                        ),
                );
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .key_context(LIST_CONTEXT)
            .child(self.render_field(&self.timer_input.clone(), cx))
            .child(rows)
    }

    #[allow(clippy::too_many_lines, reason = "one page, read top to bottom")]
    fn render_stopwatch(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = timers::text();
        let now = timers::now_ms();
        let watch = state(cx).board.stopwatch.clone();
        let running = watch.is_running();
        let elapsed = watch.elapsed(now);
        let mut laps = div()
            .id("laps")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px_4()
            .pb_2();
        // The lap being run, then the others, newest first.
        let mut shown: Vec<(usize, i64, i64)> = Vec::new();
        if let Some(&last) = watch.laps.last() {
            shown.push((watch.laps.len() + 1, elapsed - last, elapsed));
            let mut done: Vec<(usize, i64, i64)> = Vec::new();
            let mut start = 0;
            for (i, total) in watch.laps.iter().enumerate() {
                done.push((i + 1, total - start, *total));
                start = *total;
            }
            shown.extend(done.into_iter().rev());
        }
        for (n, lap, total) in shown {
            laps = laps.child(
                div()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme::divider())
                    .text_size(px(13.))
                    .child(
                        div()
                            .text_color(theme::muted())
                            .child(i18n::fill(t.lap_n, n)),
                    )
                    .child(timers::format_stopwatch(lap))
                    .child(
                        div()
                            .text_color(theme::muted())
                            .child(timers::format_stopwatch(total)),
                    ),
            );
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .key_context(STOPWATCH_CONTEXT)
            .track_focus(&self.body_focus)
            .child(
                div()
                    .flex_none()
                    .pt_6()
                    .pb_4()
                    .flex()
                    .justify_center()
                    .text_size(px(52.))
                    .font_weight(gpui::FontWeight::LIGHT)
                    .child(timers::format_stopwatch(elapsed)),
            )
            .child(
                div()
                    .flex_none()
                    .pb_4()
                    .flex()
                    .justify_center()
                    .gap_2()
                    .child(
                        button(
                            "sw-toggle",
                            if running { t.pause } else { t.start },
                            !running,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.toggle_stopwatch(&ToggleStopwatch, window, cx);
                            },
                        )),
                    )
                    .when(running, |d| {
                        d.child(button("sw-lap", t.lap, false).on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.lap(&Lap, window, cx),
                        )))
                    })
                    .when(!running && !watch.is_reset(), |d| {
                        d.child(button("sw-reset", t.reset, false).on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.reset_stopwatch(&ResetStopwatch, window, cx);
                            },
                        )))
                    }),
            )
            .child(laps)
    }

    fn render_alarms(&self, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = timers::text();
        let now = timers::now_ms();
        let list: Vec<timers::Alarm> = state(cx).board.alarms.clone();
        let mut rows = div()
            .id("alarms-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py_2();
        if list.is_empty() {
            rows = rows.child(empty(t.no_alarms));
        }
        for (index, alarm) in list.iter().enumerate() {
            let id = alarm.id;
            let mut detail = Vec::new();
            if !alarm.label.is_empty() {
                detail.push(alarm.label.clone());
            }
            if let Some(next) = alarm.next.filter(|_| alarm.enabled) {
                detail.push(i18n::fill(t.rings_in, timers::format_until(next - now)));
            }
            rows = rows.child(
                row(("alarm", index), index == self.selected).child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(26.))
                                        .font_weight(gpui::FontWeight::LIGHT)
                                        .when(!alarm.enabled, |d| d.text_color(theme::muted()))
                                        .child(timers::format_time_of_day(
                                            alarm.hour,
                                            alarm.minute,
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme::muted())
                                        .truncate()
                                        .child(detail.join(" · ")),
                                ),
                        )
                        .child(
                            chip(
                                ("repeat", id),
                                if alarm.repeat { t.every_day } else { t.once },
                            )
                            .when(alarm.repeat, |d| d.text_color(theme::accent()))
                            .on_click(cx.listener(
                                move |_, _: &ClickEvent, _, cx| {
                                    state_mut(cx).board.toggle_repeat(id);
                                    changed(cx);
                                },
                            )),
                        )
                        .child(switch(("on", id), alarm.enabled).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle(id, cx)),
                        ))
                        .child(round_button(("delete", id), "✕", false).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.delete(id, cx)),
                        )),
                ),
            );
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .key_context(LIST_CONTEXT)
            .child(self.render_field(&self.alarm_input.clone(), cx))
            .child(rows)
    }

    fn render_ring(&self, ring: &Ring, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let t = timers::text();
        let (icon, title, big, again) = match ring {
            Ring::Alarm { hour, minute, .. } => (
                "⏰",
                t.alarm.title,
                timers::format_time_of_day(*hour, *minute),
                i18n::fill(t.snooze, timers::SNOOZE_MINUTES),
            ),
            Ring::Timer { duration_ms, .. } => (
                "⏱️",
                t.time_up,
                timers::format_length(*duration_ms),
                t.repeat.to_owned(),
            ),
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .px_6()
            .key_context(RING_CONTEXT)
            .track_focus(&self.body_focus)
            .child(div().text_size(px(34.)).child(icon))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::muted())
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(42.))
                    .line_height(px(50.))
                    .font_weight(gpui::FontWeight::LIGHT)
                    .child(big),
            )
            .when(!ring.label().is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(16.))
                        .text_center()
                        .child(ring.label().to_owned()),
                )
            })
            .child(
                div()
                    .pt_3()
                    .flex()
                    .gap_2()
                    .child(button("ring-again", again, false).on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.again(window, cx)),
                    ))
                    .child(button("ring-stop", t.stop, true).on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.end_ring(window, cx)),
                    )),
            )
    }
}

/// Dragging the header or the footer moves the window.
fn drag_area(area: gpui::Div) -> gpui::Div {
    area.window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

/// A row of the timer or alarm list.
fn row(id: impl Into<gpui::ElementId>, selected: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .mx_2()
        .px_3()
        .py_2()
        .flex()
        .flex_col()
        .rounded_md()
        .when(selected, |d| d.bg(theme::hover()))
}

fn empty(text: &'static str) -> impl IntoElement {
    div()
        .px_4()
        .py_3()
        .text_size(px(13.))
        .text_color(theme::muted())
        .child(text)
}

/// A text button; `primary` is filled with the accent colour.
fn button(
    id: &'static str,
    label: impl Into<SharedString>,
    primary: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .min_w(px(96.))
        .h(px(32.))
        .px_4()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .when(primary, |d| {
            d.bg(theme::accent())
                .text_color(theme::on_accent())
                .hover(|d| d.opacity(0.9))
        })
        .when(!primary, |d| {
            d.bg(theme::icon_background())
                .hover(|d| d.bg(theme::selected()))
        })
        .child(label.into())
}

/// A small round button with a symbol.
fn round_button(
    id: impl Into<gpui::ElementId>,
    symbol: &'static str,
    accent: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .cursor_pointer()
        .text_size(px(13.))
        .bg(theme::icon_background())
        .when(accent, |d| d.text_color(theme::accent()))
        .hover(|d| d.bg(theme::selected()))
        .child(symbol)
}

/// A small pill with text.
fn chip(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .px_2()
        .py(px(2.))
        .rounded_full()
        .cursor_pointer()
        .text_size(px(12.))
        .bg(theme::hover())
        .hover(|d| d.bg(theme::selected()))
        .child(label.into())
}

/// An on/off switch.
fn switch(id: impl Into<gpui::ElementId>, on: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .w(px(36.))
        .h(px(20.))
        .p(px(2.))
        .flex()
        .items_center()
        .when(on, |d| d.justify_end().bg(theme::accent()))
        .when(!on, |d| d.justify_start().bg(theme::switch_off()))
        .rounded_full()
        .cursor_pointer()
        .child(div().size(px(16.)).rounded_full().bg(if on {
            theme::on_accent()
        } else {
            theme::muted()
        }))
}

impl Render for TimersWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let ring = state(cx).rings.first().cloned();
        self.selected = self.selected.min(self.row_count(cx).saturating_sub(1));
        let body = match (&ring, self.tab) {
            (Some(ring), _) => self.render_ring(ring, cx).into_any_element(),
            (None, Tab::Timer) => self.render_timers(cx).into_any_element(),
            (None, Tab::Stopwatch) => self.render_stopwatch(cx).into_any_element(),
            (None, Tab::Alarm) => self.render_alarms(cx).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_close))
            .on_action(cx.listener(Self::next_tab))
            .on_action(cx.listener(Self::previous_tab))
            .on_action(cx.listener(Self::show_timers))
            .on_action(cx.listener(Self::show_stopwatch))
            .on_action(cx.listener(Self::show_alarms))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::toggle_selected))
            .on_action(cx.listener(Self::delete_selected))
            .on_action(cx.listener(Self::restart_selected))
            .on_action(cx.listener(Self::toggle_stopwatch))
            .on_action(cx.listener(Self::lap))
            .on_action(cx.listener(Self::reset_stopwatch))
            .on_action(cx.listener(Self::dismiss))
            .on_action(cx.listener(Self::snooze))
            .bg(theme::background())
            .text_color(theme::text())
            .font_family(theme::FONT_FAMILY)
            .child(self.render_header(cx))
            .child(body)
            .child(self.render_footer(cx))
    }
}
