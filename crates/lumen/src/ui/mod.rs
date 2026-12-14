//! The launcher window.

mod code_input;
mod launcher;
mod note_editor;
pub mod notes;
pub mod position;
mod text_input;
pub mod theme;
pub mod timers;

use gpui::{
    App, AppContext as _, Focusable as _, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions,
};
pub use launcher::Launcher;

use crate::state::{self, AppState, ShowOnOpen};

pub fn bind_keys(cx: &mut App) {
    text_input::bind_keys(cx);
    code_input::bind_keys(cx);
    note_editor::bind_keys(cx);
    notes::bind_keys(cx);
    timers::bind_keys(cx);
    launcher::bind_keys(cx);
}

/// Shows the launcher, or hides it if it is already visible.
pub fn toggle_launcher(cx: &mut App) {
    let state = cx.global::<AppState>();
    if state.opening {
        return;
    }
    if let Some(window) = state.window
        && window
            .update(cx, |_, window, _| window.remove_window())
            .is_ok()
    {
        return;
    }
    open_launcher(cx);
}

/// Shows the launcher, bringing it to the front if it is already open
/// (a click on the notification-area icon).
pub fn show_launcher(cx: &mut App) {
    let state = cx.global::<AppState>();
    if state.opening {
        return;
    }
    if let Some(window) = state.window
        && window
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    open_launcher(cx);
}

/// Shows the launcher with its settings open.
pub fn show_settings(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if state.opening {
        state.show_on_open = Some(ShowOnOpen::Settings);
        return;
    }
    if let Some(window) = state.window
        && window
            .update(cx, |launcher, window, cx| {
                window.activate_window();
                launcher.open_settings(window, cx);
            })
            .is_ok()
    {
        return;
    }
    cx.global_mut::<AppState>().show_on_open = Some(ShowOnOpen::Settings);
    open_launcher(cx);
}

/// The clipboard history's shortcut: shows the history (opening the
/// launcher if needed), or hides the launcher if it already shows it.
pub fn toggle_clipboard(cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    if state.opening {
        state.show_on_open = Some(ShowOnOpen::Clipboard);
        return;
    }
    if let Some(window) = state.window
        && window
            .update(cx, |launcher, window, cx| {
                if launcher.is_in_clipboard() {
                    window.remove_window();
                } else {
                    window.activate_window();
                    launcher.open_clipboard(window, cx);
                }
            })
            .is_ok()
    {
        return;
    }
    cx.global_mut::<AppState>().show_on_open = Some(ShowOnOpen::Clipboard);
    open_launcher(cx);
}

/// Something new was recorded: the history, if shown, lists it.
pub fn clipboard_changed(cx: &mut App) {
    if let Some(window) = cx.global::<AppState>().window {
        let _ = window.update(cx, |launcher, _, cx| launcher.refresh_clipboard(cx));
    }
}

pub fn open_launcher(cx: &mut App) {
    // Windows may have switched between light and dark since last time.
    refresh_theme(cx);
    // Entries of the clipboard history are pasted where the user was.
    cx.global_mut::<AppState>().clipboard.target = lumen_windows::foreground_window();
    let state = cx.global_mut::<AppState>();
    state.opening = true;
    state.details.clear();
    let placement = position::launcher_placement(cx);
    let origin = placement.origin;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(placement.bounds)),
        display_id: placement.display_id,
        titlebar: None,
        // Borderless, top-most tool window: no taskbar button.
        kind: WindowKind::PopUp,
        focus: true,
        show: true,
        // Dragged by the search bar and the footer (`HTCAPTION` areas).
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Blurred,
        app_id: Some("Lumen".to_owned()),
        ..Default::default()
    };
    let opening = cx.open_window(options, |window, cx| cx.new(|cx| Launcher::new(window, cx)));
    cx.spawn(async move |cx| {
        let result = opening.await;
        let hwnd = cx.update(|cx| {
            let state = cx.global_mut::<AppState>();
            state.opening = false;
            match result {
                Ok(handle) => {
                    state.window = Some(handle);
                    handle
                        .update(cx, |launcher, window, cx| {
                            window.activate_window();
                            window.focus(&launcher.focus_handle(cx), cx);
                            match cx.global_mut::<AppState>().show_on_open.take() {
                                Some(ShowOnOpen::Settings) => launcher.open_settings(window, cx),
                                Some(ShowOnOpen::Clipboard) => launcher.open_clipboard(window, cx),
                                None => {}
                            }
                            raw_hwnd(window)
                        })
                        .ok()
                        .flatten()
                }
                Err(err) => {
                    log::error!("cannot open the launcher window: {err:#}");
                    None
                }
            }
        });
        // Outside the update above: the resize it causes reaches GPUI at once.
        if let Some(hwnd) = hwnd {
            lumen_windows::remove_window_frame(hwnd, origin);
        }
    })
    .detach();
    state::refresh_apps(cx);
    state::refresh_games(cx);
    state::refresh_rates(cx);
}

/// Picks the light or dark palette from `appearance` (for `"system"`, the
/// theme Windows gives apps) and repaints the open windows if it changed.
pub fn refresh_theme(cx: &mut App) {
    let appearance = cx.global::<AppState>().config.appearance;
    let light = appearance.is_light(lumen_windows::system_uses_light_theme());
    if light != theme::is_light() {
        log::info!("{} theme", if light { "light" } else { "dark" });
        theme::set_light(light);
        cx.refresh_windows();
    }
}

/// The raw `HWND` of `window`, if it has one.
pub(crate) fn raw_hwnd(window: &gpui::Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    // `Window::window_handle` (inherent, GPUI's handle) shadows the trait method.
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}
