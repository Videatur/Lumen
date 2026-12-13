//! The user's language and regional formats.
//!
//! - Interface language: the first EU language among the Windows display
//!   languages (`GetUserPreferredUILanguages`), then the regional format
//!   (`GetUserDefaultLocaleName`), then English.
//! - Numbers, dates and times: the user's regional settings
//!   (`GetLocaleInfoEx` on the user default locale), customizations
//!   included, falling back to the customary formats of the language.

use lumen_core::i18n::{Lang, Locale};

/// The locale to use: `forced` (from the configuration) or the system
/// language, with the system's number and date formats.
pub fn system_locale(forced: Option<Lang>) -> Locale {
    let preferred = imp::preferred_languages();
    let region = imp::user_locale_name();
    let lang = forced.unwrap_or_else(|| {
        Lang::negotiate(
            preferred
                .iter()
                .map(String::as_str)
                .chain(region.as_deref()),
        )
    });
    let mut locale = Locale::new(lang);
    // Spanish and Polish do not group 4-digit numbers: follow the region's
    // language for that detail too.
    if let Some(region_lang) = region.as_deref().and_then(Lang::from_tag) {
        locale.number.min_grouping = region_lang.messages().number.min_grouping;
    }
    imp::apply_regional_formats(&mut locale);
    log::info!(
        "language {} (display languages {preferred:?}, region {}), number {:?}, date {:?} {:?}",
        lang.code(),
        region.as_deref().unwrap_or("?"),
        locale.number,
        locale.date,
        locale.time
    );
    locale
}

/// The user's display languages, most preferred first (`it-IT`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn display_languages() -> Vec<String> {
    imp::preferred_languages()
}

#[cfg(windows)]
mod imp {
    use lumen_core::i18n::Locale;
    use windows::Win32::Globalization::{
        GetLocaleInfoEx, GetUserDefaultLocaleName, GetUserPreferredUILanguages, LOCALE_SDECIMAL,
        LOCALE_SSHORTDATE, LOCALE_SSHORTTIME, LOCALE_STHOUSAND, MUI_LANGUAGE_NAME,
    };
    use windows::core::{PCWSTR, PWSTR};

    /// `LOCALE_NAME_MAX_LENGTH`.
    const MAX_NAME: usize = 85;

    /// The user's display languages, most preferred first (`it-IT`).
    pub(super) fn preferred_languages() -> Vec<String> {
        let mut count = 0u32;
        let mut len = 0u32;
        // SAFETY: a null buffer asks for the needed length in `len`.
        if unsafe {
            GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &raw mut count, None, &raw mut len)
        }
        .is_err()
            || len == 0
        {
            return Vec::new();
        }
        let mut buffer = vec![0u16; len as usize];
        // SAFETY: `buffer` holds `len` characters, as the call asked for.
        if unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &raw mut count,
                Some(PWSTR(buffer.as_mut_ptr())),
                &raw mut len,
            )
        }
        .is_err()
        {
            return Vec::new();
        }
        // A double-null-terminated list of names.
        buffer
            .split(|&c| c == 0)
            .filter(|name| !name.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }

    /// The user's regional format (`it-IT`).
    pub(super) fn user_locale_name() -> Option<String> {
        let mut buffer = [0u16; MAX_NAME];
        // SAFETY: the buffer is valid for its whole length.
        let len = unsafe { GetUserDefaultLocaleName(&mut buffer) };
        let len = usize::try_from(len).ok().filter(|&l| l > 1)?;
        Some(String::from_utf16_lossy(&buffer[..len - 1]))
    }

    /// A string setting of the user default locale.
    fn info(kind: u32) -> Option<String> {
        let mut buffer = [0u16; 128];
        // SAFETY: a null name is `LOCALE_NAME_USER_DEFAULT`; the buffer is
        // valid for its whole length.
        let len = unsafe { GetLocaleInfoEx(PCWSTR::null(), kind, Some(&mut buffer)) };
        let len = usize::try_from(len).ok().filter(|&l| l > 0)?;
        Some(String::from_utf16_lossy(&buffer[..len - 1]))
    }

    pub(super) fn apply_regional_formats(locale: &mut Locale) {
        if let Some(decimal) = info(LOCALE_SDECIMAL).and_then(|s| s.chars().next()) {
            locale.number.decimal = decimal;
        }
        if let Some(group) = info(LOCALE_STHOUSAND) {
            locale.number.group = group.chars().next();
        }
        // The patterns live for the whole run: leaking them once is fine.
        if let Some(date) = info(LOCALE_SSHORTDATE).filter(|d| !d.is_empty()) {
            locale.date = Box::leak(date.into_boxed_str());
        }
        if let Some(time) = info(LOCALE_SSHORTTIME).filter(|t| !t.is_empty()) {
            locale.time = Box::leak(time.into_boxed_str());
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use lumen_core::i18n::Locale;

    /// `LANGUAGE` / `LC_ALL` / `LC_MESSAGES` / `LANG` (`it_IT.UTF-8`).
    pub(super) fn preferred_languages() -> Vec<String> {
        ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|var| std::env::var(var).ok())
            .flat_map(|value| {
                value
                    .split(':')
                    .map(|tag| tag.split('.').next().unwrap_or(tag).to_owned())
                    .collect::<Vec<_>>()
            })
            .filter(|tag| !tag.is_empty() && tag != "C" && tag != "POSIX")
            .collect()
    }

    pub(super) fn user_locale_name() -> Option<String> {
        None
    }

    pub(super) fn apply_regional_formats(_: &mut Locale) {}
}
