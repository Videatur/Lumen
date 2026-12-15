//! Application-wide state, stored as a GPUI global.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;
use gpui::{App, Global, Task, WindowHandle, WindowId};
use lumen_core::clipboard::{self, ClipboardHistory, Policy};
use lumen_core::config::FileSearchConfig;
use lumen_core::convert::{Rates, RatesStore};
use lumen_core::dictionary::DictionaryService;
use lumen_core::flight::FlightService;
use lumen_core::games::GameIndex;
use lumen_core::hotkey::Hotkey;
use lumen_core::notes::{NoteStore, NotesSaver};
use lumen_core::platform::{
    ActionExecutor, AppDiscovery, ContentSearcher, FileInspector, FileSearcher, GameCatalog,
    HttpClient, IconLoader, SettingsCatalog,
};
use lumen_core::providers::AppIndex;
use lumen_core::snippets::SnippetStore;
use lumen_core::stocks::StockService;
use lumen_core::system_settings::SettingsIndex;
use lumen_core::weather::WeatherService;
use lumen_core::wiki::WikiService;
use lumen_core::{Action, Config, Engine, SearchItem, i18n};
use lumen_windows::{ClipboardMonitor, DpapiProtector, HotkeyListener};

use crate::icons::Images;
use crate::ui::Launcher;
use crate::ui::notes::{NotesWindow, Target};

/// The app list is refreshed on open if older than this.
const APP_INDEX_MAX_AGE: Duration = Duration::from_mins(10);
/// The games are looked for again on open if older than this, so a game
/// just installed shows up.
const GAMES_MAX_AGE: Duration = Duration::from_mins(1);
/// After a failed download (offline), exchange rates are retried on open
/// no sooner than this.
const RATES_RETRY: Duration = Duration::from_mins(10);

pub struct AppState {
    pub config: Config,
    /// `config.toml`, where the settings view saves.
    pub config_path: Option<PathBuf>,
    /// The file-index options the running index was started with.
    pub started_file_search: FileSearchConfig,
    /// Generation of the last configuration written to disk; saves run on
    /// background threads and an older one must not overwrite a newer one.
    pub saved_generation: Arc<Mutex<u64>>,
    pub save_generation: u64,
    pub engine: Engine,
    pub apps: AppIndex,
    pub discovery: Arc<dyn AppDiscovery>,
    pub file_searcher: Arc<dyn FileSearcher>,
    /// Searches inside files (Windows Search).
    pub content_searcher: Arc<dyn ContentSearcher>,
    pub executor: Arc<dyn ActionExecutor>,
    pub icon_loader: Arc<dyn IconLoader>,
    pub images: Images,
    /// Reads the facts of the preview panel.
    pub inspector: Arc<dyn FileInspector>,
    pub details: crate::details::DetailsCache,
    /// Exchange rates used by the converter (cached on disk).
    pub rates: RatesStore,
    pub rates_path: Option<PathBuf>,
    pub http: Arc<dyn HttpClient>,
    pub rates_attempted_at: Option<Instant>,
    /// Weather forecasts (in memory), downloaded by the launcher.
    pub weather: WeatherService,
    /// Wikipedia articles (in memory), downloaded by the launcher.
    pub wiki: WikiService,
    /// Word definitions (in memory), downloaded by the launcher.
    pub dictionary: DictionaryService,
    /// Translations (in memory), downloaded by the launcher.
    pub translate: lumen_core::translate::TranslateService,
    /// Flight status (in memory), downloaded by the launcher.
    pub flights: FlightService,
    /// Stock quotes (in memory), downloaded by the launcher.
    pub stocks: StockService,
    /// Places (in memory), downloaded by the launcher.
    pub maps: lumen_core::maps::MapService,
    /// Map tiles, cached on disk.
    pub tiles: lumen_core::maps::tiles::TileCache,
    /// Asks GIPHY for the GIF grid (nothing cached).
    pub gifs: lumen_core::gifs::GifService,
    pub usage_path: Option<PathBuf>,
    pub snippets: Snippets,
    pub notes: Notes,
    /// Timers, the stopwatch, alarms and their window.
    pub timers: crate::ui::timers::Timers,
    /// Pages of the Windows Settings app, loaded in the background.
    pub system_settings: SystemSettings,
    /// Installed games, found in the background.
    pub games: Games,
    /// The clipboard history and what watches the clipboard.
    pub clipboard: Clipboard,
    pub window: Option<WindowHandle<Launcher>>,
    /// A window is being created (guards against double hotkey presses).
    pub opening: bool,
    /// What to show as soon as the window being opened is ready: the
    /// settings ("Settings" in the menu of the notification-area icon),
    /// the clipboard history (its shortcut was pressed) or a search (the
    /// colour just picked).
    pub show_on_open: Option<ShowOnOpen>,
    pub indexing_apps: bool,
    pub apps_indexed_at: Option<Instant>,
    /// Keeps the global hotkey registered; replaced when it is changed.
    pub hotkey: Option<HotkeyListener>,
    /// Where hotkey presses are sent.
    pub hotkey_tx: UnboundedSender<()>,
    /// The icon in the notification area, if the shell accepted it.
    #[expect(dead_code, reason = "only kept alive: dropping it removes the icon")]
    pub tray: Option<lumen_windows::TrayIcon>,
}

impl Global for AppState {}

/// The user's snippets, searched by the engine and edited by the snippet
/// views, and where they are saved.
pub struct Snippets {
    pub store: SnippetStore,
    /// `snippets.json`.
    pub path: Option<PathBuf>,
    /// Generation of the last list written to disk; saves run on
    /// background threads and an older one must not overwrite a newer one.
    saved_generation: Arc<Mutex<u64>>,
    generation: u64,
}

impl Snippets {
    /// Reads `snippets.json` (empty if missing).
    pub fn load() -> Self {
        let path = Config::snippets_path();
        Self {
            store: path.as_deref().map_or_default(SnippetStore::load),
            path,
            saved_generation: Arc::default(),
            generation: 0,
        }
    }
}

/// A view of the launcher to open with the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShowOnOpen {
    Settings,
    Clipboard,
    /// This text typed in the search bar.
    Query(String),
}

/// The clipboard history, the thread that records the copies, and its
/// shortcut.
pub struct Clipboard {
    pub history: ClipboardHistory,
    /// Records every copy while the history is on (the history itself
    /// leaves the copies out while it is off).
    _monitor: Option<ClipboardMonitor>,
    hotkey: Option<HotkeyListener>,
    hotkey_tx: UnboundedSender<()>,
    /// The window that was active when the launcher appeared: entries
    /// are pasted into it.
    pub target: Option<isize>,
}

impl Clipboard {
    /// Reads the history and starts watching the clipboard; each entry
    /// recorded is signalled on `changed`.
    pub fn load(
        config: &Config,
        hotkey_tx: UnboundedSender<()>,
        changed: UnboundedSender<()>,
    ) -> Self {
        let policy = Policy::from_config(&config.clipboard);
        let now = clipboard::now_ms();
        let history = match Config::clipboard_dir() {
            Some(dir) => ClipboardHistory::load(&dir, Arc::new(DpapiProtector), policy, now),
            None => ClipboardHistory::in_memory(policy),
        };
        let recorder = history.clone();
        let monitor = ClipboardMonitor::spawn(move |captured| {
            if recorder.record(captured, clipboard::now_ms()) {
                let _ = changed.unbounded_send(());
            }
        })
        .inspect_err(|err| log::error!("{err}"))
        .ok();
        Self {
            history,
            _monitor: monitor,
            hotkey: None,
            hotkey_tx,
            target: None,
        }
    }

    /// Registers the shortcut of `config`, if there is one.
    pub fn listen(&mut self, config: &Config) -> Result<(), ApplyError> {
        self.hotkey = None;
        let Some(parsed) = config.clipboard.parsed_hotkey() else {
            return Ok(());
        };
        let hotkey = parsed.map_err(|_| ApplyError::HotkeyUnavailable)?;
        match listen(&hotkey, self.hotkey_tx.clone()) {
            Ok(listener) => {
                self.hotkey = Some(listener);
                Ok(())
            }
            Err(err) => {
                log::error!("{err}");
                Err(ApplyError::HotkeyUnavailable)
            }
        }
    }
}

/// The user's notes and their window.
pub struct Notes {
    pub store: NoteStore,
    /// Writes them to `%APPDATA%\Lumen\notes`; `None` without a
    /// configuration folder.
    pub saver: Option<NotesSaver>,
    pub window: Option<WindowHandle<NotesWindow>>,
    /// The window is being created.
    pub opening: bool,
    /// What to show once the window being created is ready.
    pub pending: Option<Target>,
    /// The text selected in another program is being read for a new note.
    pub capturing: bool,
    /// Keeps the notes shortcut registered; replaced when it is changed.
    pub hotkey: Option<HotkeyListener>,
    /// Where presses of the notes shortcut are sent.
    pub hotkey_tx: UnboundedSender<()>,
}

impl Notes {
    /// Reads the notes (none if the folder is missing) and starts the
    /// thread that writes them.
    pub fn load(hotkey_tx: UnboundedSender<()>) -> Self {
        let dir = Config::notes_dir();
        let store = dir.as_deref().map_or_default(NoteStore::load);
        let saver = dir.and_then(|dir| {
            NotesSaver::spawn(dir)
                .inspect_err(|err| log::error!("{err}"))
                .ok()
        });
        Self {
            store,
            saver,
            window: None,
            opening: false,
            pending: None,
            capturing: false,
            hotkey: None,
            hotkey_tx,
        }
    }

    /// Registers the notes shortcut of `config`, if there is one.
    pub fn listen(&mut self, config: &Config) -> Result<(), ApplyError> {
        self.hotkey = None;
        let Some(parsed) = config.notes.parsed_hotkey() else {
            return Ok(());
        };
        let hotkey = parsed.map_err(|_| ApplyError::HotkeyUnavailable)?;
        match listen(&hotkey, self.hotkey_tx.clone()) {
            Ok(listener) => {
                self.hotkey = Some(listener);
                Ok(())
            }
            Err(err) => {
                log::error!("{err}");
                Err(ApplyError::HotkeyUnavailable)
            }
        }
    }
}

/// The pages and settings of the Windows Settings app.
#[derive(Default)]
pub struct SystemSettings {
    /// Empty until [`load_system_settings`] is done, and while the
    /// option `system_settings.enabled` is off.
    pub index: SettingsIndex,
    /// The Settings app's own icon font has been added to the text system.
    pub font_loaded: bool,
    /// [`load_system_settings`] is running.
    loading: bool,
}

impl SystemSettings {
    /// The icon of a setting result, if its font is available.
    pub fn glyph(&self, item: &SearchItem) -> Option<lumen_core::system_settings::Glyph> {
        let id = item.id.strip_prefix("setting:")?;
        let glyph = self.index.glyph(id)?;
        (glyph.font != lumen_core::system_settings::IconFont::Settings || self.font_loaded)
            .then_some(glyph)
    }
}

/// Loads the Settings app's index (from the cache in
/// `%LOCALAPPDATA%\Lumen` when it is current) and its icon font on a
/// background thread, then refreshes the open launcher. Does nothing when
/// the option is off or the index is already loaded (or loading); on
/// failure the settings section simply stays empty.
pub fn load_system_settings(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    let settings = &mut state.system_settings;
    if !state.config.system_settings.enabled || settings.loading || !settings.index.is_empty() {
        return;
    }
    settings.loading = true;
    let want_font = !settings.font_loaded;
    let catalog: Arc<dyn SettingsCatalog> = Arc::new(lumen_windows::WindowsSettingsCatalog::new(
        Config::settings_index_path(),
    ));
    let work = cx.background_executor().spawn(async move {
        let started = Instant::now();
        let entries = catalog.load();
        let font = want_font
            .then(|| {
                std::fs::read(lumen_windows::settings_icons_font())
                    .inspect_err(|err| log::info!("Settings icon font not loaded: {err}"))
                    .ok()
            })
            .flatten();
        (entries, started.elapsed(), font)
    });
    cx.spawn(async move |cx| {
        let (entries, elapsed, font) = work.await;
        cx.update(|cx| {
            let font_loaded = font.is_some_and(|bytes| {
                cx.text_system()
                    .add_fonts(vec![std::borrow::Cow::Owned(bytes)])
                    .inspect_err(|err| log::warn!("Settings icon font not loaded: {err}"))
                    .is_ok()
            });
            let state = cx.global_mut::<AppState>();
            let settings = &mut state.system_settings;
            settings.loading = false;
            settings.font_loaded |= font_loaded;
            if !state.config.system_settings.enabled {
                return; // switched off while loading
            }
            match entries {
                Ok(entries) => {
                    let index = &settings.index;
                    index.replace(entries);
                    log::info!(
                        "Windows settings ready: {} entries in {elapsed:.0?}, ~{} KB; {}",
                        index.len(),
                        index.heap_size() / 1024,
                        lumen_windows::ProcessMemory::current()
                            .map_or_else(|| "memory unknown".to_owned(), |m| m.to_string())
                    );
                }
                Err(err) => log::error!("Windows settings not available: {err}"),
            }
            if let Some(window) = state.window {
                let _ = window.update(cx, |launcher, _, cx| launcher.refresh(cx));
            }
        });
    })
    .detach();
}

/// The installed games.
#[derive(Default)]
pub struct Games {
    /// Empty until [`refresh_games`] is done, and while the option
    /// `results.games` is off.
    pub index: GameIndex,
    /// [`refresh_games`] is running.
    loading: bool,
    /// When the games were last looked for.
    found_at: Option<Instant>,
}

/// Looks for the installed games on a background thread, at most once
/// every [`GAMES_MAX_AGE`], then refreshes the open launcher. Does nothing
/// while the option is off; on failure the previous list stays.
pub fn refresh_games(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    let games = &mut state.games;
    let fresh = games
        .found_at
        .is_some_and(|at| at.elapsed() < GAMES_MAX_AGE);
    if !state.config.results.games || games.loading || fresh {
        return;
    }
    games.loading = true;
    let catalog: Arc<dyn GameCatalog> = Arc::new(lumen_windows::WindowsGameCatalog);
    let work = cx.background_executor().spawn(async move {
        let started = Instant::now();
        (catalog.discover(), started.elapsed())
    });
    cx.spawn(async move |cx| {
        let (found, elapsed) = work.await;
        cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            let games = &mut state.games;
            games.loading = false;
            if !state.config.results.games {
                return; // switched off while looking
            }
            games.found_at = Some(Instant::now());
            match found {
                Ok(found) => {
                    let before = games.index.len();
                    games.index.replace(found);
                    let count = games.index.len();
                    if count == before {
                        log::debug!("games: {count} in {elapsed:.0?}");
                    } else {
                        log::info!("games ready: {count} in {elapsed:.0?}");
                    }
                }
                Err(err) => log::error!("games not available: {err}"),
            }
            if let Some(window) = state.window {
                let _ = window.update(cx, |launcher, _, cx| launcher.refresh(cx));
            }
        });
    })
    .detach();
}

/// Re-indexes installed applications on a background thread if the index
/// is missing or stale, then refreshes the open launcher.
pub fn refresh_apps(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    let fresh = state
        .apps_indexed_at
        .is_some_and(|at| at.elapsed() < APP_INDEX_MAX_AGE);
    if state.indexing_apps || fresh {
        return;
    }
    state.indexing_apps = true;
    let discovery = state.discovery.clone();
    let work = cx
        .background_executor()
        .spawn(async move { discovery.discover() });
    cx.spawn(async move |cx| {
        let result = work.await;
        cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            state.indexing_apps = false;
            match result {
                Ok(apps) => {
                    state.apps.replace(apps);
                    state.apps_indexed_at = Some(Instant::now());
                }
                Err(err) => log::error!("application discovery failed: {err}"),
            }
            if let Some(window) = state.window {
                let _ = window.update(cx, |launcher, _, cx| launcher.refresh(cx));
            }
        });
    })
    .detach();
}

/// Downloads exchange rates on a background thread if the cached ones are
/// missing or old, saves them for offline use and refreshes the open
/// launcher. Failures (offline) keep the cached rates.
pub fn refresh_rates(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    let converter = &state.config.converter;
    let recently_tried = state
        .rates_attempted_at
        .is_some_and(|at| at.elapsed() < RATES_RETRY);
    if !converter.enabled || !converter.currency_rates || recently_tried || !state.rates.is_stale()
    {
        return;
    }
    state.rates_attempted_at = Some(Instant::now());
    let http = state.http.clone();
    let path = state.rates_path.clone();
    let work = cx.background_executor().spawn(async move {
        let rates = Rates::download(http.as_ref())?;
        if let Some(path) = path
            && let Err(err) = rates.save(&path)
        {
            log::warn!("cannot cache exchange rates: {err}");
        }
        Ok::<_, lumen_core::Error>(rates)
    });
    cx.spawn(async move |cx| {
        let result = work.await;
        cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            match result {
                Ok(rates) => {
                    state.rates.set(rates);
                    state.rates_attempted_at = None;
                }
                Err(err) => {
                    log::warn!("exchange rates not updated (using cached ones, if any): {err}");
                    return;
                }
            }
            if let Some(window) = state.window {
                let _ = window.update(cx, |launcher, _, cx| launcher.refresh(cx));
            }
        });
    })
    .detach();
}

/// Records the use of `item` for frecency and persists the statistics.
pub fn record_use(item: &SearchItem, cx: &mut App) {
    cx.global_mut::<AppState>().engine.record_use(item);
    save_usage(cx);
}

/// Records the use of `id`, which is not a result (an emoji of the grid:
/// `emoji:😀`), and persists the statistics.
pub fn record_usage(id: &str, cx: &mut App) {
    cx.global_mut::<AppState>().engine.record_id(id);
    save_usage(cx);
}

fn save_usage(cx: &mut App) {
    let state = cx.global::<AppState>();
    let Some(path) = state.usage_path.clone() else {
        return;
    };
    let usage = state.engine.usage().clone();
    cx.background_executor()
        .spawn(async move {
            if let Err(err) = usage.save(&path) {
                log::warn!("cannot save usage statistics: {err}");
            }
        })
        .detach();
}

/// Runs a platform action off the UI thread.
pub fn execute(action: Action, cx: &App) {
    let executor = cx.global::<AppState>().executor.clone();
    cx.background_executor()
        .spawn(async move {
            if let Err(err) = executor.execute(&action) {
                // Only the kind of action: its data may be copied text or
                // a search typed in the launcher, which stay out of the log.
                let debug = format!("{action:?}");
                let kind: String = debug.chars().take_while(|c| c.is_alphanumeric()).collect();
                log::error!("cannot execute {kind}: {err}");
            }
        })
        .detach();
}

/// Registers `hotkey`; presses are sent to `tx`.
pub fn listen(hotkey: &Hotkey, tx: UnboundedSender<()>) -> lumen_core::Result<HotkeyListener> {
    HotkeyListener::spawn(hotkey, move || {
        let _ = tx.unbounded_send(());
    })
}

/// A configuration the running app could not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyError {
    /// The new hotkey cannot be registered (used by another program).
    HotkeyUnavailable,
}

/// Puts `config` into effect at once: language, hotkey, providers.
/// The file index keeps its startup options until `Lumen` restarts
/// (see [`restart_needed`]). Nothing changes if the hotkey cannot be
/// registered.
pub fn apply_config(config: Config, cx: &mut App) -> Result<(), ApplyError> {
    let state = cx.global_mut::<AppState>();
    if config.hotkey != state.config.hotkey {
        let hotkey = config
            .parsed_hotkey()
            .map_err(|_| ApplyError::HotkeyUnavailable)?;
        // Free the old shortcut first: it may be the same keys spelt differently.
        state.hotkey = None;
        match listen(&hotkey, state.hotkey_tx.clone()) {
            Ok(listener) => state.hotkey = Some(listener),
            Err(err) => {
                log::error!("{err}");
                state.hotkey = state
                    .config
                    .parsed_hotkey()
                    .ok()
                    .and_then(|old| listen(&old, state.hotkey_tx.clone()).ok());
                return Err(ApplyError::HotkeyUnavailable);
            }
        }
    }
    if config.notes.hotkey != state.config.notes.hotkey && state.notes.listen(&config).is_err() {
        // Back to the shortcut that worked.
        let old = state.config.clone();
        let _ = state.notes.listen(&old);
        return Err(ApplyError::HotkeyUnavailable);
    }
    if config.timers.hotkey != state.config.timers.hotkey && state.timers.listen(&config).is_err() {
        let old = state.config.clone();
        let _ = state.timers.listen(&old);
        return Err(ApplyError::HotkeyUnavailable);
    }
    if config.clipboard.hotkey != state.config.clipboard.hotkey
        && state.clipboard.listen(&config).is_err()
    {
        let old = state.config.clone();
        let _ = state.clipboard.listen(&old);
        return Err(ApplyError::HotkeyUnavailable);
    }
    if config.clipboard != state.config.clipboard {
        state
            .clipboard
            .history
            .set_policy(Policy::from_config(&config.clipboard), clipboard::now_ms());
    }
    let on_top_changed = config.notes.always_on_top != state.config.notes.always_on_top;
    let timers_on_top_changed = config.timers.always_on_top != state.config.timers.always_on_top;
    let sound_changed = config.timers.sound != state.config.timers.sound;
    state.translate.set_config(config.translate.clone());
    if config.language != state.config.language {
        i18n::init(lumen_windows::system_locale(config.language_override()));
    }
    state.engine = Engine::new(
        &config,
        state.apps.clone(),
        state.engine.usage().clone(),
        state.rates.clone(),
        state.weather.clone(),
        state.wiki.clone(),
        state.dictionary.clone(),
        state.flights.clone(),
        state.stocks.clone(),
        state.snippets.store.clone(),
        state.notes.store.clone(),
        state.system_settings.index.clone(),
        state.games.index.clone(),
    )
    .with_maps(state.maps.clone(), &config.maps)
    .with_gifs(&config.gifs)
    .with_emoji(&config.emoji);
    if config.launch_at_startup != state.config.launch_at_startup
        && let Err(err) = lumen_windows::set_launch_at_startup(config.launch_at_startup, true)
    {
        log::error!("{err}");
    }
    if !config.system_settings.enabled {
        // Free the entries; they are read again (from the cache) when
        // the option is switched back on.
        state.system_settings.index.replace(Vec::new());
    }
    if !config.results.games {
        // Free the list; the games are looked for again when the option
        // is switched back on.
        state.games.index.replace(Vec::new());
        state.games.found_at = None;
    }
    state.config = config;
    if on_top_changed {
        crate::ui::notes::apply_always_on_top(cx);
    }
    if timers_on_top_changed {
        crate::ui::timers::apply_always_on_top(cx);
    }
    if sound_changed {
        crate::ui::timers::preview_sound(cx);
    }
    crate::ui::refresh_theme(cx);
    refresh_rates(cx);
    load_system_settings(cx);
    refresh_games(cx);
    Ok(())
}

/// Whether file-index options changed since startup.
pub fn restart_needed(cx: &App) -> bool {
    let state = cx.global::<AppState>();
    let (now, started) = (&state.config.file_search, &state.started_file_search);
    now.enabled != started.enabled
        || now.mode != started.mode
        || now.scopes != started.scopes
        || now.exclude != started.exclude
        || now.rescan_minutes != started.rescan_minutes
}

/// Writes the current configuration to `config.toml` on a background
/// thread, keeping the file's comments.
pub fn save_config(cx: &mut App) -> Task<Result<(), String>> {
    let state = cx.global_mut::<AppState>();
    let Some(path) = state.config_path.clone() else {
        return Task::ready(Err("no configuration folder".to_owned()));
    };
    state.save_generation += 1;
    let generation = state.save_generation;
    let config = state.config.clone();
    let saved = state.saved_generation.clone();
    cx.background_executor().spawn(async move {
        let mut saved = saved.lock().unwrap_or_else(PoisonError::into_inner);
        if *saved > generation {
            return Ok(()); // a newer configuration is already on disk
        }
        config.save(&path).map_err(|err| {
            log::error!("cannot save the configuration: {err}");
            err.to_string()
        })?;
        *saved = generation;
        log::info!("configuration saved to {}", path.display());
        Ok(())
    })
}

/// Writes the snippets to `snippets.json` on a background thread.
pub fn save_snippets(cx: &mut App) -> Task<Result<(), String>> {
    let snippets = &mut cx.global_mut::<AppState>().snippets;
    let Some(path) = snippets.path.clone() else {
        return Task::ready(Err("no configuration folder".to_owned()));
    };
    snippets.generation += 1;
    let generation = snippets.generation;
    let saved = snippets.saved_generation.clone();
    let snippets = snippets.store.snapshot();
    cx.background_executor().spawn(async move {
        let mut saved = saved.lock().unwrap_or_else(PoisonError::into_inner);
        if *saved > generation {
            return Ok(()); // newer snippets are already on disk
        }
        SnippetStore::save(&snippets, &path).map_err(|err| {
            log::error!("cannot save the snippets: {err}");
            err.to_string()
        })?;
        *saved = generation;
        Ok(())
    })
}

/// Starts a new `Lumen` and quits this one. The new process waits for
/// this one to release the single-instance lock.
pub fn restart(cx: &mut App) {
    let spawned = std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .arg(crate::RESTART_ARG)
            .spawn()
    });
    match spawned {
        Ok(_) => cx.quit(),
        Err(err) => log::error!("cannot restart Lumen: {err}"),
    }
}

pub fn on_window_closed(cx: &mut App, id: WindowId) {
    let state = cx.global_mut::<AppState>();
    if state.window.is_some_and(|w| w.window_id() == id) {
        state.window = None;
    }
    if state.notes.window.is_some_and(|w| w.window_id() == id) {
        state.notes.window = None;
    }
    if state.timers.window.is_some_and(|w| w.window_id() == id) {
        state.timers.window = None;
    }
}
