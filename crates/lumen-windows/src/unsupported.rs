//! Stand-ins used when building on a non-Windows host, so that the whole
//! workspace compiles and the UI can be worked on anywhere.

use lumen_core::config::FileSearchConfig;
use lumen_core::hotkey::Hotkey;
use lumen_core::platform::{
    ActionExecutor, AppDiscovery, AppEntry, FileHit, FileInspector, FileSearcher, HttpClient,
    IconImage, IconLoader,
};
use lumen_core::preview::FileDetails;
use lumen_core::{Action, Error, Result};

const WHY: &str = "Lumen's system integration is Windows-only";

#[derive(Debug, Default, Clone, Copy)]
pub struct ShellAppDiscovery;

impl AppDiscovery for ShellAppDiscovery {
    fn discover(&self) -> Result<Vec<AppEntry>> {
        Err(Error::Unsupported(WHY))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ShellExecutor;

impl ActionExecutor for ShellExecutor {
    fn execute(&self, _: &Action) -> Result<()> {
        Err(Error::Unsupported(WHY))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ShellIconLoader;

impl IconLoader for ShellIconLoader {
    fn load(&self, _: &str, _: u32) -> Result<Option<IconImage>> {
        Err(Error::Unsupported(WHY))
    }
}

pub const HELPER_ARG: &str = "--index-helper";

pub fn is_elevated() -> bool {
    false
}

pub fn run_index_helper(_: &str, _: u32) -> Result<()> {
    Err(Error::Unsupported(WHY))
}

#[derive(Debug, Clone)]
pub struct WindowsFileIndex;

impl WindowsFileIndex {
    pub fn start(_: FileSearchConfig) -> Self {
        Self
    }

    pub fn awaiting_elevation(&self) -> bool {
        false
    }
}

impl FileSearcher for WindowsFileIndex {
    fn search(
        &self,
        _: &str,
        _: &lumen_core::file_filter::Filters,
        _: usize,
    ) -> Result<Vec<FileHit>> {
        Err(Error::Unsupported(WHY))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsSearch;

impl lumen_core::platform::ContentSearcher for WindowsSearch {
    fn search(
        &self,
        _: &str,
        _: &lumen_core::file_filter::Filters,
        _: usize,
    ) -> Result<Vec<std::path::PathBuf>> {
        Err(Error::Unsupported(WHY))
    }
}

#[derive(Debug)]
pub struct HotkeyListener;

impl HotkeyListener {
    pub fn spawn(_: &Hotkey, _: impl Fn() + Send + 'static) -> Result<Self> {
        Err(Error::Unsupported(WHY))
    }
}

#[derive(Debug)]
pub struct SingleInstance;

impl SingleInstance {
    pub fn acquire(_: &str) -> Result<Option<Self>> {
        Ok(Some(Self))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WinHttpClient;

impl HttpClient for WinHttpClient {
    fn get(&self, _: &str) -> Result<Vec<u8>> {
        Err(Error::Unsupported(WHY))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ShellFileInspector;

impl FileInspector for ShellFileInspector {
    fn details(&self, _: &std::path::Path) -> Result<FileDetails> {
        Err(Error::Unsupported(WHY))
    }
}

/// Nothing to do off Windows.
pub fn make_floating(_hwnd: isize, _on_top: bool) {}

/// Nothing to do off Windows.
pub fn set_always_on_top(_hwnd: isize, _on_top: bool) {}

/// Nothing to do off Windows.
pub fn move_window_into(
    _hwnd: isize,
    _x: i32,
    _y: i32,
    _work: lumen_core::window_position::PixelRect,
) {
}

/// No pointer off Windows.
pub fn pointer_position() -> Option<(i32, i32)> {
    None
}

/// No other programs to read off Windows.
pub fn selected_text() -> Option<String> {
    None
}

/// No sound off Windows.
pub fn play_sound(_sound: &str, _looping: bool) {}

/// No sound off Windows.
pub fn stop_sound() {}

/// The time zone is unknown off Windows: UTC.
pub fn local_time_of(unix_seconds: i64) -> Option<lumen_core::preview::LocalTime> {
    lumen_core::notes::utc_time(unix_seconds)
}

/// Nothing to do: only Windows draws the frame this removes.
pub fn remove_window_frame(_hwnd: isize, _origin: Option<(i32, i32)>) {}

/// No Windows app theme to follow: dark.
pub fn system_uses_light_theme() -> bool {
    false
}

/// Never called: only the Windows window reports drags.
pub fn on_window_moved(_callback: fn(i32, i32)) {}

#[derive(Debug, Clone)]
pub struct WindowsSettingsCatalog;

impl WindowsSettingsCatalog {
    pub fn new(_: Option<std::path::PathBuf>) -> Self {
        Self
    }
}

impl lumen_core::platform::SettingsCatalog for WindowsSettingsCatalog {
    fn load(&self) -> Result<Vec<lumen_core::system_settings::SettingEntry>> {
        Err(Error::Unsupported(WHY))
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsGameCatalog;

impl lumen_core::platform::GameCatalog for WindowsGameCatalog {
    fn discover(&self) -> Result<Vec<lumen_core::games::GameEntry>> {
        Err(Error::Unsupported(WHY))
    }
}

/// Never read: there is no Settings app.
pub fn settings_icons_font() -> std::path::PathBuf {
    std::path::PathBuf::new()
}

/// No monitors known: the launcher opens at its default position.
pub fn monitors() -> Vec<lumen_core::window_position::Monitor> {
    Vec::new()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Open,
    Settings,
    Restart,
    Quit,
}

#[derive(Debug)]
pub struct TrayIcon;

impl TrayIcon {
    pub fn spawn(_: impl Fn(TrayCommand) + Send + 'static) -> Result<Self> {
        Err(Error::Unsupported(WHY))
    }
}

pub const SERVICE_ARG: &str = "--service";
pub const INSTALL_ARG: &str = "--install";
pub const UNINSTALL_ARG: &str = "--uninstall";

pub enum Setup {
    RunInstalled(std::path::PathBuf),
    Install,
}

pub fn setup_action() -> Setup {
    Setup::Install
}

pub fn is_installed_copy() -> bool {
    false
}

pub fn launch_installed() -> Result<()> {
    Err(Error::Unsupported(WHY))
}

pub fn message(_: &str, _: bool) {}

pub fn run_install() -> Result<()> {
    Err(Error::Unsupported(WHY))
}

pub fn run_uninstall(_: &[String]) -> Result<()> {
    Err(Error::Unsupported(WHY))
}

pub fn run_service() -> Result<()> {
    Err(Error::Unsupported(WHY))
}

pub fn harden_dll_search() {}

pub fn service_log_dir() -> Result<std::path::PathBuf> {
    Err(Error::Unsupported(WHY))
}

pub const AUTOSTART_ARG: &str = "--autostart";

pub fn set_launch_at_startup(_: bool, _: bool) -> Result<()> {
    Err(Error::Unsupported(WHY))
}

/// Never sees a copy off Windows.
#[derive(Debug)]
pub struct ClipboardMonitor;

impl ClipboardMonitor {
    pub fn spawn(_: impl Fn(lumen_core::clipboard::Captured) + Send + 'static) -> Result<Self> {
        Err(Error::Unsupported(WHY))
    }
}

/// Keeps the data as it is off Windows.
#[derive(Debug, Default, Clone, Copy)]
pub struct DpapiProtector;

impl lumen_core::platform::DataProtector for DpapiProtector {
    fn protect(&self, data: &[u8]) -> Result<Vec<u8>> {
        Ok(data.to_vec())
    }

    fn unprotect(&self, data: &[u8]) -> Result<Vec<u8>> {
        Ok(data.to_vec())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pasted {
    Yes,
    Elevated,
    NoWindow,
}

pub fn foreground_window() -> Option<isize> {
    None
}

pub fn paste_into(_: isize) -> Pasted {
    Pasted::NoWindow
}

/// No screen to pick from off Windows.
pub fn pick_color() -> Option<[u8; 3]> {
    None
}

pub fn write_image(_: &[u8]) -> Result<()> {
    Err(Error::Unsupported(WHY))
}

pub fn write_files(_: &[&str]) -> Result<()> {
    Err(Error::Unsupported(WHY))
}

pub fn write_gif(_: &str, _: &str, _: &str) -> Result<()> {
    Err(Error::Unsupported(WHY))
}

pub fn app_display_name(_: &str) -> Option<String> {
    None
}

/// The system's emoji font: none off Windows (every emoji is shown).
pub struct EmojiFont;

impl EmojiFont {
    pub fn has(&self, _: char) -> bool {
        true
    }
}

pub fn emoji_font() -> Option<EmojiFont> {
    None
}
