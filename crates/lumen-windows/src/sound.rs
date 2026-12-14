//! The sound of alarms and ended timers, with `PlaySoundW`.

use windows::Win32::Media::Audio::{
    PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FILENAME, SND_FLAGS, SND_LOOP, SND_NODEFAULT,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Plays `sound` (see `lumen_core::timers::SOUNDS`) without waiting, over
/// and over when `looping`, until [`stop_sound`] or another sound.
/// `"default"` is the alarm of the Windows sound scheme; a sound that
/// cannot be played falls back to it, then to the "exclamation" sound.
pub fn play_sound(sound: &str, looping: bool) {
    let flags = SND_ASYNC | SND_NODEFAULT | if looping { SND_LOOP } else { SND_FLAGS(0) };
    if !sound.eq_ignore_ascii_case("default") && is_plain_name(sound) {
        let dir = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let path = std::path::Path::new(&dir)
            .join("Media")
            .join(format!("{sound}.wav"));
        if path.is_file() {
            // SAFETY: a NUL-terminated wide path that outlives the call.
            if unsafe { PlaySoundW(&HSTRING::from(path.as_os_str()), None, flags | SND_FILENAME) }
                .as_bool()
            {
                return;
            }
        }
        log::warn!("cannot play {}; using the Windows alarm", path.display());
    }
    // SAFETY: static wide strings; PlaySound copies what it needs.
    unsafe {
        if PlaySoundW(w!("Notification.Looping.Alarm"), None, flags | SND_ALIAS).as_bool() {
            return;
        }
        if !PlaySoundW(w!("SystemExclamation"), None, SND_ASYNC | SND_ALIAS).as_bool() {
            log::warn!("no sound could be played");
        }
    }
}

/// Stops the sound started by [`play_sound`].
pub fn stop_sound() {
    // SAFETY: a null sound stops the one playing.
    let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)) };
}

/// A file name without a folder: `Alarm01`, not `..\x`.
fn is_plain_name(sound: &str) -> bool {
    !sound.is_empty()
        && sound
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == ' ')
}
