//! Windows integration for `Lumen`, built on [windows-rs](https://github.com/microsoft/windows-rs).
//!
//! | Need                 | Windows API                                                        |
//! |----------------------|--------------------------------------------------------------------|
//! | Installed apps       | Shell `AppsFolder` known folder (`IShellItem` / `IEnumShellItems`) |
//! | File index           | NTFS MFT (`FSCTL_ENUM_USN_DATA`) + USN journal (`FSCTL_READ_USN_JOURNAL`) |
//! | File index fallback  | Parallel `FindFirstFileExW` walk                                   |
//! | Index service        | Windows service (`LumenIndex`) + named pipe, installed via `runas` |
//! | Elevated helper      | `ShellExecuteExW("runas")` + named pipe (fallback)                 |
//! | Icons and thumbnails | `IShellItemImageFactory::GetImage`                                 |
//! | Preview details      | `SHGetFileInfoW`, `GetFileAttributesExW`, version resource, `IShellLinkW` |
//! | Launching            | `ShellExecuteW`, `explorer /select`                                |
//! | System commands      | `LockWorkStation`, `SetSuspendState`, `SHEmptyRecycleBinW`, ...    |
//! | Exchange rates       | `WinHTTP` GET (system TLS and proxy)                               |
//! | Language, formats   | `GetUserPreferredUILanguages`, `GetLocaleInfoEx`                   |
//! | Global shortcut      | `RegisterHotKey` on a dedicated message-loop thread                |
//! | Notification icon    | `Shell_NotifyIconW` + `TrackPopupMenuEx` on its own thread         |
//! | Installation         | Self-install to `%ProgramFiles%\Lumen`, Start menu `.lnk`, `Uninstall` key |
//! | Launch at sign-in    | `HKCU\…\CurrentVersion\Run` value                                 |
//! | Single instance      | Named mutex (`CreateMutexW`)                                       |
//! | Frameless window     | Subclassed `WM_NCCALCSIZE`                                         |
//! | Floating notes       | `WS_EX_TOOLWINDOW` + `SetWindowPos(HWND_TOPMOST)`                  |
//! | Alarm sound          | `PlaySoundW` (sound scheme alias or `%SystemRoot%\Media\*.wav`)    |
//! | Window position      | `WM_EXITSIZEMOVE`, `EnumDisplayMonitors`, `GetDpiForMonitor`       |
//! | Settings pages       | `AllSystemSettings_*.xml` + `SHLoadIndirectString`                 |
//! | Selected text        | UI Automation `TextPattern`, else `SendInput` Ctrl+C and the clipboard put back |
//! | Clipboard history    | `AddClipboardFormatListener`, DPAPI (`CryptProtectData`), `SendInput` |
//! | Installed games      | Launchers' manifests and registry keys, `PackageFamilyNameFromId`  |
//! | Emoji glyphs         | DirectWrite `IDWriteFont::HasCharacter` (Segoe UI Emoji)           |
//! | Pick Color           | `BitBlt(CAPTUREBLT)` snapshot, full-screen popup, `StretchBlt` loupe |
//!
//! On other platforms the same types exist but return
//! [`lumen_core::Error::Unsupported`], so the workspace still builds and
//! the core can be developed and tested anywhere.

#[cfg(windows)]
mod appearance;
#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod autostart;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod color_picker;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod elevation;
#[cfg(windows)]
mod emoji_font;
#[cfg(windows)]
mod executor;
#[cfg(windows)]
mod file_index;
#[cfg(windows)]
mod floating;
#[cfg(windows)]
mod frame;
#[cfg(windows)]
mod games;
#[cfg(windows)]
mod hotkey;
#[cfg(windows)]
mod http;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod inspect;
#[cfg(windows)]
mod install;
mod locale;
mod memory;
#[cfg(windows)]
mod monitors;
#[cfg(windows)]
mod ntfs;
#[cfg(windows)]
mod pipe;
#[cfg(windows)]
mod secure;
#[cfg(windows)]
mod selection;
#[cfg(windows)]
mod service;
#[cfg(windows)]
mod single_instance;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod system_settings;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod volumes;
#[cfg(windows)]
mod walk;
#[cfg(windows)]
mod windows_search;

#[cfg(windows)]
pub use appearance::system_uses_light_theme;
#[cfg(windows)]
pub use apps::ShellAppDiscovery;
#[cfg(windows)]
pub use autostart::{AUTOSTART_ARG, set_launch_at_startup};
#[cfg(windows)]
pub use clipboard::{
    ClipboardMonitor, DpapiProtector, Pasted, foreground_window, paste_into, write_files,
    write_gif, write_image,
};
#[cfg(windows)]
pub use color_picker::pick_color;
#[cfg(windows)]
pub use elevation::is_elevated;
#[cfg(windows)]
pub use emoji_font::{EmojiFont, emoji_font};
#[cfg(windows)]
pub use executor::ShellExecutor;
#[cfg(windows)]
pub use file_index::{HELPER_ARG, WindowsFileIndex, run_index_helper};
#[cfg(windows)]
pub use floating::{make_floating, move_window_into, set_always_on_top};
#[cfg(windows)]
pub use frame::{on_window_moved, remove_window_frame};
#[cfg(windows)]
pub use games::WindowsGameCatalog;
#[cfg(windows)]
pub use hotkey::HotkeyListener;
#[cfg(windows)]
pub use http::WinHttpClient;
#[cfg(windows)]
pub use icons::ShellIconLoader;
#[cfg(windows)]
pub use inspect::app_display_name;
#[cfg(windows)]
pub use inspect::{ShellFileInspector, local_time_of};
#[cfg(windows)]
pub use install::{
    INSTALL_ARG, Setup, UNINSTALL_ARG, is_installed_copy, launch_installed, message, run_install,
    run_uninstall, setup_action,
};
pub use locale::system_locale;
pub use memory::ProcessMemory;
#[cfg(windows)]
pub use monitors::monitors;
#[cfg(windows)]
pub use secure::{harden_dll_search, service_log_dir};
#[cfg(windows)]
pub use selection::{pointer_position, selected_text};
#[cfg(windows)]
pub use service::{SERVICE_ARG, run_service};
#[cfg(windows)]
pub use single_instance::SingleInstance;
#[cfg(windows)]
pub use sound::{play_sound, stop_sound};
#[cfg(windows)]
pub use system_settings::{WindowsSettingsCatalog, settings_icons_font};
#[cfg(windows)]
pub use tray::{TrayCommand, TrayIcon};
#[cfg(windows)]
pub use windows_search::WindowsSearch;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use unsupported::{
    AUTOSTART_ARG, ClipboardMonitor, DpapiProtector, EmojiFont, HELPER_ARG, HotkeyListener,
    INSTALL_ARG, Pasted, SERVICE_ARG, Setup, ShellAppDiscovery, ShellExecutor, ShellFileInspector,
    ShellIconLoader, SingleInstance, TrayCommand, TrayIcon, UNINSTALL_ARG, WinHttpClient,
    WindowsFileIndex, WindowsGameCatalog, WindowsSearch, WindowsSettingsCatalog, app_display_name,
    emoji_font, foreground_window, harden_dll_search, is_elevated, is_installed_copy,
    launch_installed, local_time_of, make_floating, message, monitors, move_window_into,
    on_window_moved, paste_into, pick_color, play_sound, pointer_position, remove_window_frame,
    run_index_helper, run_install, run_service, run_uninstall, selected_text, service_log_dir,
    set_always_on_top, set_launch_at_startup, settings_icons_font, setup_action, stop_sound,
    system_uses_light_theme, write_files, write_gif, write_image,
};
