//! Icon in the notification area (`Shell_NotifyIconW`).
//!
//! A way to reach `Lumen` when the global shortcut does not work: a click
//! opens the launcher, the context menu offers settings, restart and quit.
//! Like the hotkey, the icon lives on a dedicated thread with its own
//! hidden window and message loop; commands are forwarded to a callback.
//! Menu labels are read from [`i18n::t`] each time the menu opens, so they
//! follow a language change. The icon is added again when Explorer
//! restarts (`TaskbarCreated`).

use std::cell::RefCell;
use std::sync::mpsc;
use std::thread::JoinHandle;

use lumen_core::{Error, Result, i18n};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT,
    NINF_KEY, NOTIFY_ICON_DATA_FLAGS, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, HICON, HMENU, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadImageW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow,
    TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, TranslateMessage,
    WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_NULL, WNDCLASSW,
    WS_OVERLAPPED,
};
use windows::core::{HSTRING, PCWSTR, w};

/// What the user picked on the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    /// Click on the icon, or "Open" in the menu.
    Open,
    Settings,
    Restart,
    Quit,
}

impl TrayCommand {
    const MENU: [Self; 4] = [Self::Open, Self::Settings, Self::Restart, Self::Quit];

    /// Menu item id (never 0: `TrackPopupMenuEx` returns 0 when dismissed).
    fn id(self) -> usize {
        match self {
            Self::Open => 1,
            Self::Settings => 2,
            Self::Restart => 3,
            Self::Quit => 4,
        }
    }

    fn label(self) -> &'static str {
        let m = i18n::t();
        match self {
            Self::Open => m.settings.open_lumen,
            Self::Settings => lumen_core::SystemCommand::LumenSettings.title(),
            Self::Restart => m.settings.restart_now,
            Self::Quit => lumen_core::SystemCommand::QuitLumen.title(),
        }
    }
}

/// Enter or space on the focused icon (`NIN_KEYSELECT` of `shellapi.h`).
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
/// Message the shell sends for mouse and keyboard events on the icon.
const WM_TRAY: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
/// Resource id of the application icon (`crates/lumen/lumen.rc`).
const APP_ICON: u16 = 1;

type Handler = Box<dyn Fn(TrayCommand)>;

/// State of the tray thread, reached from its window procedure.
struct Tray {
    on_command: Handler,
    icon: HICON,
    /// `TaskbarCreated`: Explorer (re)started and the icon must be added again.
    taskbar_created: u32,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// The icon; removed when dropped.
pub struct TrayIcon {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for TrayIcon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrayIcon")
            .field("hwnd", &self.hwnd)
            .finish_non_exhaustive()
    }
}

impl TrayIcon {
    /// Adds the icon; `on_command` runs on the tray thread.
    pub fn spawn(on_command: impl Fn(TrayCommand) + Send + 'static) -> Result<Self> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<isize>>();
        let thread = std::thread::Builder::new()
            .name("lumen-tray".into())
            .spawn(move || {
                let hwnd = match create_window() {
                    Ok(hwnd) => hwnd,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                // SAFETY: plain FFI call with a constant string.
                let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
                let icon = load_small_icon();
                TRAY.with_borrow_mut(|tray| {
                    *tray = Some(Tray {
                        on_command: Box::new(on_command),
                        icon,
                        taskbar_created,
                    });
                });
                if let Err(err) = add_icon(hwnd, icon) {
                    let _ = ready_tx.send(Err(err));
                    // SAFETY: the window was created on this thread.
                    let _ = unsafe { DestroyWindow(hwnd) };
                } else {
                    let _ = ready_tx.send(Ok(hwnd.0 as isize));
                    log::info!("notification area icon added");
                }
                run_message_loop();
                TRAY.with_borrow_mut(|tray| {
                    if let Some(tray) = tray.take()
                        && !tray.icon.is_invalid()
                    {
                        // SAFETY: the icon was loaded by us without LR_SHARED.
                        let _ = unsafe { DestroyIcon(tray.icon) };
                    }
                });
            })
            .map_err(|e| Error::Platform(format!("cannot spawn the tray thread: {e}")))?;
        let hwnd = ready_rx
            .recv()
            .map_err(|_| Error::Platform("tray thread exited early".into()))??;
        Ok(Self {
            hwnd,
            thread: Some(thread),
        })
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        // WM_CLOSE removes the icon and ends the thread's message loop.
        // SAFETY: the window belongs to the tray thread, alive until joined.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut _)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A hidden top-level window: unlike a message-only window, it receives
/// the `TaskbarCreated` broadcast.
fn create_window() -> Result<HWND> {
    let class = w!("Lumen.TrayWindow");
    // SAFETY: plain FFI calls; `class` is a static string, the window
    // procedure lives for the whole program.
    unsafe {
        let instance = GetModuleHandleW(None)
            .map_err(|e| Error::Platform(format!("GetModuleHandleW: {e}")))?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Fails harmlessly if the class exists (a second icon after a restart).
        RegisterClassW(&raw const wc);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Lumen"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| Error::Platform(format!("cannot create the tray window: {e}")))
    }
}

/// The application icon at the small-icon size of the system DPI.
fn load_small_icon() -> HICON {
    // SAFETY: plain FFI calls; the icon resource is linked into the exe.
    unsafe {
        let dpi = GetDpiForSystem();
        let (cx, cy) = (
            GetSystemMetricsForDpi(SM_CXSMICON, dpi),
            GetSystemMetricsForDpi(SM_CYSMICON, dpi),
        );
        let Ok(instance) = GetModuleHandleW(None) else {
            return HICON::default();
        };
        match LoadImageW(
            Some(instance.into()),
            PCWSTR(usize::from(APP_ICON) as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        ) {
            Ok(handle) => HICON(handle.0),
            Err(err) => {
                log::warn!("cannot load the application icon: {err}");
                HICON::default()
            }
        }
    }
}

fn icon_data(hwnd: HWND, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).expect("small struct"),
        hWnd: hwnd,
        uID: ICON_ID,
        uFlags: flags,
        ..Default::default()
    }
}

fn add_icon(hwnd: HWND, icon: HICON) -> Result<()> {
    let mut data = icon_data(hwnd, NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP);
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = icon;
    let tip: Vec<u16> = "Lumen".encode_utf16().collect();
    data.szTip[..tip.len()].copy_from_slice(&tip);
    // SAFETY: `data` is fully initialised and outlives the calls.
    unsafe {
        if !Shell_NotifyIconW(NIM_ADD, &raw const data).as_bool() {
            return Err(Error::Platform("Shell_NotifyIconW(NIM_ADD) failed".into()));
        }
        // Version 4: clicks arrive as NIN_SELECT, the menu key as WM_CONTEXTMENU.
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &raw const data);
    }
    Ok(())
}

fn run_message_loop() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid out-pointer; 0 means WM_QUIT, -1 an error.
    while unsafe { GetMessageW(&raw mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: `msg` was filled by GetMessageW.
        unsafe {
            let _ = TranslateMessage(&raw const msg);
            DispatchMessageW(&raw const msg);
        }
    }
}

fn dispatch(command: TrayCommand) {
    TRAY.with_borrow(|tray| {
        if let Some(tray) = tray {
            (tray.on_command)(command);
        }
    });
}

/// Shows the context menu at the cursor and returns the chosen command.
fn show_menu(hwnd: HWND) -> Option<TrayCommand> {
    // SAFETY: plain FFI calls on the tray thread; the menu is destroyed below.
    unsafe {
        let menu: HMENU = CreatePopupMenu().ok()?;
        for (i, command) in TrayCommand::MENU.into_iter().enumerate() {
            if i == 1 || i == TrayCommand::MENU.len() - 1 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            }
            let label = HSTRING::from(command.label());
            let _ = AppendMenuW(menu, MF_STRING, command.id(), &label);
        }
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&raw mut cursor);
        // Without this the menu does not close when clicking elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN).0,
            cursor.x,
            cursor.y,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        let chosen = usize::try_from(chosen.0).ok()?;
        TrayCommand::MENU.into_iter().find(|c| c.id() == chosen)
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            // Version 4: the low word of lParam is the event.
            let event = u32::try_from(lparam.0 & 0xffff).unwrap_or_default();
            match event {
                NIN_SELECT | NIN_KEYSELECT => dispatch(TrayCommand::Open),
                WM_CONTEXTMENU => {
                    if let Some(command) = show_menu(hwnd) {
                        dispatch(command);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let data = icon_data(hwnd, NOTIFY_ICON_DATA_FLAGS(0));
            // SAFETY: removes the icon added by this window, then destroys it.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &raw const data);
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: ends the message loop of this (the tray) thread.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            let restarted = TRAY.with_borrow(|tray| {
                tray.as_ref()
                    .filter(|t| t.taskbar_created != 0 && t.taskbar_created == msg)
                    .map(|t| t.icon)
            });
            if let Some(icon) = restarted {
                log::info!("Explorer restarted: adding the notification area icon again");
                if let Err(err) = add_icon(hwnd, icon) {
                    log::warn!("{err}");
                }
                return LRESULT(0);
            }
            // SAFETY: default handling of every other message.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}
