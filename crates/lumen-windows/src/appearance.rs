//! The light or dark theme Windows gives apps.

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

/// Whether Windows apps are light (Settings › Personalization › Colors ›
/// "Choose your default app mode"). Dark when the value cannot be read.
pub fn system_uses_light_theme() -> bool {
    let mut light = 0u32;
    let mut size = u32::try_from(size_of_val(&light)).unwrap_or(0);
    // SAFETY: `light` is a writable DWORD of `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&raw mut size),
        )
    };
    status.is_ok() && light == 1
}
