//! `Lumen`: a Spotlight/Raycast-style launcher for Windows 11.
//!
//! Press the global shortcut (default <kbd>Alt</kbd>+<kbd>Space</kbd>) to
//! search installed apps, file names (an index of the NTFS master file
//! table, kept live by the USN journal), file contents (Windows Search) and
//! system commands, or evaluate maths. Searches stay on this PC.

// Release builds are GUI apps without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod details;
mod icons;
mod logging;
mod state;
mod ui;

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui::QuitMode;
use lumen_core::convert::{Rates, RatesStore};
use lumen_core::dictionary::DictionaryService;
use lumen_core::flight::FlightService;
use lumen_core::hotkey::Hotkey;
use lumen_core::providers::AppIndex;
use lumen_core::stocks::StockService;
use lumen_core::usage::UsageStore;
use lumen_core::weather::WeatherService;
use lumen_core::wiki::WikiService;
use lumen_core::{Config, Engine};
use lumen_windows::{
    AUTOSTART_ARG, HELPER_ARG, INSTALL_ARG, SERVICE_ARG, ShellAppDiscovery, ShellExecutor,
    ShellFileInspector, ShellIconLoader, SingleInstance, TrayCommand, TrayIcon, UNINSTALL_ARG,
    WinHttpClient, WindowsFileIndex, WindowsSearch,
};

use crate::state::AppState;

const DEFAULT_HOTKEY: &str = "alt+space";
/// Passed by [`state::restart`]: wait for the old instance to exit.
pub const RESTART_ARG: &str = "--restart";
/// How long a restarted instance waits for the old one.
const RESTART_WAIT: Duration = Duration::from_secs(10);
/// How long the first window waits for the UAC prompt of the index helper.
const ELEVATION_WAIT: Duration = Duration::from_secs(30);

/// The single-instance lock; after a restart, retried until the old
/// instance has exited.
fn acquire_instance(restarted: bool) -> anyhow::Result<Option<SingleInstance>> {
    let started = std::time::Instant::now();
    loop {
        if let Some(instance) = SingleInstance::acquire("Lumen.SingleInstance")? {
            return Ok(Some(instance));
        }
        if !restarted || started.elapsed() > RESTART_WAIT {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn load_config(path: Option<&std::path::Path>) -> Config {
    let Some(path) = path else {
        return Config::default();
    };
    match Config::load_or_create(path) {
        Ok(config) => {
            log::info!("configuration: {}", path.display());
            config
        }
        Err(err) => {
            log::error!("{err}; using defaults");
            Config::default()
        }
    }
}

/// The last downloaded exchange rates, so currencies convert offline too;
/// fresh ones are fetched in the background when the launcher opens.
fn cached_rates(path: Option<&std::path::Path>) -> RatesStore {
    let rates = RatesStore::default();
    if let Some(cached) = path.and_then(|p| Rates::load(p).ok()) {
        log::info!("exchange rates of {} loaded from cache", cached.date);
        rates.set(cached);
    }
    rates
}

/// The elevated file-index helper: `lumen.exe --index-helper <pipe> <pid>`.
fn run_helper(args: &[String]) -> anyhow::Result<()> {
    logging::init("index-helper");
    let (Some(pipe), Some(pid)) = (args.get(2), args.get(3).and_then(|p| p.parse().ok())) else {
        anyhow::bail!("usage: {HELPER_ARG} <pipe> <parent-pid>");
    };
    let result = lumen_windows::run_index_helper(pipe, pid);
    if let Err(err) = &result {
        log::error!("index helper failed: {err}");
    }
    Ok(result?)
}

/// The interface language from `config.toml`, for the setup's messages.
fn init_language() {
    let config = Config::default_path()
        .and_then(|path| Config::load_or_create(&path).ok())
        .unwrap_or_default();
    lumen_core::i18n::init(lumen_windows::system_locale(config.language_override()));
}

/// This executable is not the installed one: start the installed copy if
/// it is the same build, else install or update it (one UAC prompt) and
/// start it. Returns false to run this copy instead (prompt refused, or
/// the installation failed).
fn run_setup() -> bool {
    match lumen_windows::setup_action() {
        lumen_windows::Setup::RunInstalled(exe) => match lumen_windows::launch_installed() {
            Ok(()) => true,
            Err(err) => {
                logging::init("setup");
                log::error!("cannot start {}: {err}", exe.display());
                false
            }
        },
        lumen_windows::Setup::Install => {
            init_language();
            logging::init("setup");
            match lumen_windows::run_install() {
                Ok(()) => true,
                Err(err) => {
                    log::error!("installation: {err}");
                    lumen_windows::message(
                        &lumen_core::i18n::fill(
                            lumen_core::i18n::t().settings.install_failed,
                            &err,
                        ),
                        true,
                    );
                    false
                }
            }
        }
    }
}

/// The index service and the installer: log, run, report.
fn run_tool(
    name: &str,
    init_log: fn(&str) -> Option<std::path::PathBuf>,
    run: impl FnOnce() -> lumen_core::Result<()>,
) -> anyhow::Result<()> {
    init_log(name);
    let result = run();
    if let Err(err) = &result {
        log::error!("{name} failed: {err}");
    }
    Ok(result?)
}

#[allow(
    clippy::too_many_lines,
    reason = "the startup wiring, read top to bottom"
)]
fn main() -> anyhow::Result<()> {
    // Before anything loads a DLL by name: only from System32.
    lumen_windows::harden_dll_search();
    // API keys in config.toml are encrypted for this Windows user.
    #[cfg(windows)]
    lumen_core::secret::set_protector(Box::new(lumen_windows::DpapiProtector));
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some(HELPER_ARG) => return run_helper(&args),
        Some(SERVICE_ARG) => {
            return run_tool(
                "index-service",
                logging::init_service,
                lumen_windows::run_service,
            );
        }
        Some(INSTALL_ARG) => {
            init_language();
            return run_tool("install", logging::init, || {
                lumen_windows::run_install().inspect_err(|err| {
                    lumen_windows::message(
                        &lumen_core::i18n::fill(lumen_core::i18n::t().settings.install_failed, err),
                        true,
                    );
                })
            });
        }
        Some(UNINSTALL_ARG) => {
            init_language();
            logging::init("uninstall");
            return Ok(lumen_windows::run_uninstall(&args)?);
        }
        _ => {}
    }
    // A release build outside %ProgramFiles%\Lumen is the setup.
    if cfg!(not(debug_assertions))
        && args.len() == 1
        && !lumen_windows::is_installed_copy()
        && run_setup()
    {
        return Ok(());
    }
    // Started by the `Run` entry at sign-in: stay in the background.
    let autostart = args.iter().any(|a| a == AUTOSTART_ARG);

    let restarted = args.get(1).map(String::as_str) == Some(RESTART_ARG);
    let Some(_instance) = acquire_instance(restarted)? else {
        return Ok(()); // already running: keep the running instance's log
    };
    // Before logging creates %LOCALAPPDATA%\Lumen: keep the user's data
    // from the time the app was called RustLight.
    Config::migrate_legacy_dirs();
    if let Some(path) = logging::init("lumen") {
        log::info!("log file: {}", path.display());
    }
    logging::log_memory_periodically(Duration::from_secs(10), Duration::from_mins(15));

    let config_path = Config::default_path();
    let config = load_config(config_path.as_deref());
    lumen_core::i18n::init(lumen_windows::system_locale(config.language_override()));
    // Keeps the `Run` entry pointing at this executable (or removes it).
    if let Err(err) = lumen_windows::set_launch_at_startup(config.launch_at_startup, false) {
        log::error!("{err}");
    }
    let hotkey: Hotkey = config.parsed_hotkey().unwrap_or_else(|err| {
        log::error!("{err}; falling back to {DEFAULT_HOTKEY}");
        DEFAULT_HOTKEY.parse().expect("default hotkey is valid")
    });

    let usage_path = Config::usage_path();
    let apps = AppIndex::default();
    let rates_path = Config::rates_path();
    let rates = cached_rates(rates_path.as_deref());
    let weather = WeatherService::default();
    let wiki = WikiService::default();
    let dictionary = DictionaryService::default();
    let translate = lumen_core::translate::TranslateService::new(config.translate.clone());
    let flights = FlightService::default();
    let stocks = StockService::default();
    let maps = lumen_core::maps::MapService::default();
    let snippets = state::Snippets::load();
    let (notes_tx, notes_rx) = futures::channel::mpsc::unbounded::<()>();
    let mut notes = state::Notes::load(notes_tx);
    // A shortcut already taken leaves the notes reachable from the launcher.
    let _ = notes.listen(&config);
    let (timers_tx, timers_rx) = futures::channel::mpsc::unbounded::<()>();
    let mut timers = ui::timers::Timers::load(timers_tx);
    let _ = timers.listen(&config);
    let (clipboard_tx, clipboard_rx) = futures::channel::mpsc::unbounded::<()>();
    let (copied_tx, copied_rx) = futures::channel::mpsc::unbounded::<()>();
    let mut clipboard = state::Clipboard::load(&config, clipboard_tx, copied_tx);
    let _ = clipboard.listen(&config);
    let system_settings = state::SystemSettings::default();
    let games = state::Games::default();
    let engine = Engine::new(
        &config,
        apps.clone(),
        usage_path.as_deref().map_or_default(UsageStore::load),
        rates.clone(),
        weather.clone(),
        wiki.clone(),
        dictionary.clone(),
        flights.clone(),
        stocks.clone(),
        snippets.store.clone(),
        notes.store.clone(),
        system_settings.index.clone(),
        games.index.clone(),
    )
    .with_maps(maps.clone(), &config.maps)
    .with_gifs(&config.gifs)
    .with_emoji(&config.emoji);
    let file_searcher = Arc::new(WindowsFileIndex::start(config.file_search.clone()));
    let file_index = file_searcher.clone();

    // The hotkey thread only signals; all UI work happens on the main thread.
    let (hotkey_tx, hotkey_rx) = futures::channel::mpsc::unbounded::<()>();
    let listener = state::listen(&hotkey, hotkey_tx.clone())
        .inspect_err(|err| log::error!("{err}"))
        .ok();
    // The notification-area icon: another way back when the hotkey fails.
    let (tray, tray_rx) = spawn_tray();
    // Without a hotkey or an icon there is no way to bring the window
    // back: quit when it closes.
    let quit_mode = match (&listener, &tray) {
        (None, None) => QuitMode::LastWindowClosed,
        _ => QuitMode::Explicit,
    };
    gpui_platform::application()
        .with_quit_mode(quit_mode)
        .run(move |cx| {
            ui::bind_keys(cx);
            ui::position::init();
            cx.set_global(AppState {
                started_file_search: config.file_search.clone(),
                config,
                config_path,
                saved_generation: Arc::default(),
                save_generation: 0,
                engine,
                apps,
                discovery: Arc::new(ShellAppDiscovery),
                file_searcher,
                content_searcher: Arc::new(WindowsSearch),
                executor: Arc::new(ShellExecutor),
                icon_loader: Arc::new(ShellIconLoader),
                images: icons::Images::default(),
                inspector: Arc::new(ShellFileInspector),
                details: details::DetailsCache::default(),
                rates,
                rates_path,
                http: Arc::new(WinHttpClient),
                rates_attempted_at: None,
                weather,
                wiki,
                dictionary,
                translate,
                flights,
                stocks,
                maps,
                gifs: lumen_core::gifs::GifService::default(),
                tiles: lumen_core::maps::tiles::TileCache::new(
                    lumen_core::maps::tiles::TileCache::default_dir()
                        .unwrap_or_else(|| std::env::temp_dir().join("Lumen").join("tiles")),
                ),
                usage_path,
                snippets,
                notes,
                timers,
                system_settings,
                games,
                clipboard,
                window: None,
                opening: false,
                show_on_open: None,
                indexing_apps: false,
                apps_indexed_at: None,
                hotkey: listener,
                hotkey_tx,
                tray,
            });
            cx.on_window_closed(state::on_window_closed).detach();
            ui::refresh_theme(cx);
            state::load_system_settings(cx);
            state::refresh_games(cx);
            forward_hotkey(hotkey_rx, cx);
            forward_notes_hotkey(notes_rx, cx);
            forward_timers_hotkey(timers_rx, cx);
            forward_clipboard(clipboard_rx, copied_rx, cx);
            ui::timers::start(cx);
            forward_tray(tray_rx, cx);
            log::info!("Lumen ready: press {hotkey}");
            if autostart {
                log::info!("started at sign-in: the launcher stays hidden");
            } else {
                open_after_elevation(file_index, cx);
            }
        });
    Ok(())
}

/// Toggles the launcher on every press of the global hotkey.
fn forward_hotkey(mut presses: futures::channel::mpsc::UnboundedReceiver<()>, cx: &mut gpui::App) {
    cx.spawn(async move |cx| {
        while presses.next().await.is_some() {
            cx.update(ui::toggle_launcher);
        }
    })
    .detach();
}

/// Opens a new note, or hides the notes window, on every press of its
/// shortcut.
fn forward_notes_hotkey(
    mut presses: futures::channel::mpsc::UnboundedReceiver<()>,
    cx: &mut gpui::App,
) {
    cx.spawn(async move |cx| {
        while presses.next().await.is_some() {
            cx.update(ui::notes::on_hotkey);
        }
    })
    .detach();
}

/// Shows or hides the timers window on every press of its shortcut.
/// Shows the clipboard history on every press of its shortcut, and
/// refreshes it while shown when something new is copied.
fn forward_clipboard(
    mut presses: futures::channel::mpsc::UnboundedReceiver<()>,
    mut copies: futures::channel::mpsc::UnboundedReceiver<()>,
    cx: &mut gpui::App,
) {
    cx.spawn(async move |cx| {
        while presses.next().await.is_some() {
            cx.update(ui::toggle_clipboard);
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while copies.next().await.is_some() {
            cx.update(ui::clipboard_changed);
        }
    })
    .detach();
}

fn forward_timers_hotkey(
    mut presses: futures::channel::mpsc::UnboundedReceiver<()>,
    cx: &mut gpui::App,
) {
    cx.spawn(async move |cx| {
        while presses.next().await.is_some() {
            cx.update(ui::timers::toggle);
        }
    })
    .detach();
}

/// Adds the notification-area icon; its commands arrive on the receiver.
fn spawn_tray() -> (
    Option<TrayIcon>,
    futures::channel::mpsc::UnboundedReceiver<TrayCommand>,
) {
    let (tx, rx) = futures::channel::mpsc::unbounded::<TrayCommand>();
    let tray = TrayIcon::spawn(move |command| {
        let _ = tx.unbounded_send(command);
    })
    .inspect_err(|err| log::error!("{err}"))
    .ok();
    (tray, rx)
}

/// Carries out what was picked on the notification-area icon.
fn forward_tray(
    mut commands: futures::channel::mpsc::UnboundedReceiver<TrayCommand>,
    cx: &mut gpui::App,
) {
    cx.spawn(async move |cx| {
        while let Some(command) = commands.next().await {
            cx.update(|cx| match command {
                TrayCommand::Open => ui::show_launcher(cx),
                TrayCommand::Settings => ui::show_settings(cx),
                TrayCommand::Restart => state::restart(cx),
                TrayCommand::Quit => cx.quit(),
            });
        }
    })
    .detach();
}

/// Opens the first window. The UAC prompt of the index helper takes the
/// focus, and the launcher hides when it loses it: wait until the prompt
/// is answered (or [`ELEVATION_WAIT`] passes).
fn open_after_elevation(file_index: Arc<WindowsFileIndex>, cx: &mut gpui::App) {
    cx.spawn(async move |cx| {
        let started = std::time::Instant::now();
        while file_index.awaiting_elevation() && started.elapsed() < ELEVATION_WAIT {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
        }
        cx.update(ui::open_launcher);
    })
    .detach();
}
