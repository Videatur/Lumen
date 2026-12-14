//! Localization: user-visible text, trigger keywords and number/date
//! formats for the 24 official languages of the European Union.
//!
//! Every language is a [`Messages`] constant in its own module, so a
//! missing translation is a compile error rather than a runtime fallback.
//! The active [`Locale`] is chosen at startup from the Windows display
//! language or the configuration (see `lumen_windows::locale`), can be
//! replaced from the settings view, and is read everywhere through [`t`]
//! and [`current`]; tests pin a language per thread with [`scoped`].
//!
//! Trigger keywords (weather questions, command names, conversion
//! connectors) are accepted in the active language and always in English.

mod format;
mod lang;
mod messages;

use std::cell::Cell;
use std::sync::{PoisonError, RwLock};

pub use format::{
    format_date, format_datetime, format_fixed, format_integer, format_number, format_time,
    localize_decimal,
};
pub use messages::{
    CommandText, Condition, FilterText, Messages, SettingsText, SnippetText, SystemSettingsText,
};

/// The official languages of the European Union.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Bg,
    Cs,
    Da,
    De,
    El,
    En,
    Es,
    Et,
    Fi,
    Fr,
    Ga,
    Hr,
    Hu,
    It,
    Lt,
    Lv,
    Mt,
    Nl,
    Pl,
    Pt,
    Ro,
    Sk,
    Sl,
    Sv,
}

impl Lang {
    /// Every supported language, in order of their ISO 639-1 codes.
    pub const ALL: [Self; 24] = [
        Self::Bg,
        Self::Cs,
        Self::Da,
        Self::De,
        Self::El,
        Self::En,
        Self::Es,
        Self::Et,
        Self::Fi,
        Self::Fr,
        Self::Ga,
        Self::Hr,
        Self::Hu,
        Self::It,
        Self::Lt,
        Self::Lv,
        Self::Mt,
        Self::Nl,
        Self::Pl,
        Self::Pt,
        Self::Ro,
        Self::Sk,
        Self::Sl,
        Self::Sv,
    ];

    /// ISO 639-1 code.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Bg => "bg",
            Self::Cs => "cs",
            Self::Da => "da",
            Self::De => "de",
            Self::El => "el",
            Self::En => "en",
            Self::Es => "es",
            Self::Et => "et",
            Self::Fi => "fi",
            Self::Fr => "fr",
            Self::Ga => "ga",
            Self::Hr => "hr",
            Self::Hu => "hu",
            Self::It => "it",
            Self::Lt => "lt",
            Self::Lv => "lv",
            Self::Mt => "mt",
            Self::Nl => "nl",
            Self::Pl => "pl",
            Self::Pt => "pt",
            Self::Ro => "ro",
            Self::Sk => "sk",
            Self::Sl => "sl",
            Self::Sv => "sv",
        }
    }

    /// The language of a BCP 47 tag (`it-IT`, `pt-BR`, `de`), if supported.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.split(['-', '_']).next()?.trim();
        Self::ALL
            .into_iter()
            .find(|l| l.code().eq_ignore_ascii_case(primary))
    }

    /// The first supported language of a preference list, or English.
    pub fn negotiate<'a>(tags: impl IntoIterator<Item = &'a str>) -> Self {
        tags.into_iter()
            .find_map(Self::from_tag)
            .unwrap_or(Self::En)
    }

    /// The interface text in this language.
    pub fn messages(self) -> &'static Messages {
        lang::messages(self)
    }
}

/// How numbers are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberFormat {
    pub decimal: char,
    /// Thousands separator; `None` disables grouping.
    pub group: Option<char>,
    /// Integers with fewer digits than `3 + min_grouping` are not grouped
    /// (CLDR: Spanish and Polish write `7655` but `76 550`).
    pub min_grouping: u8,
}

/// Everything locale-dependent: the language and the formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Locale {
    pub lang: Lang,
    pub messages: &'static Messages,
    pub number: NumberFormat,
    /// Short date pattern in Windows notation (`dd/MM/yyyy`).
    pub date: &'static str,
    /// Short time pattern in Windows notation (`HH:mm`).
    pub time: &'static str,
}

impl Locale {
    /// The language with its customary formats.
    pub fn new(lang: Lang) -> Self {
        let messages = lang.messages();
        Self {
            lang,
            messages,
            number: messages.number,
            date: messages.date,
            time: messages.time,
        }
    }
}

static GLOBAL: RwLock<Option<Locale>> = RwLock::new(None);

thread_local! {
    static OVERRIDE: Cell<Option<Locale>> = const { Cell::new(None) };
}

/// Sets the process-wide locale: at startup, and when the language is
/// changed in the settings. Text already on screen keeps its language
/// until it is drawn again.
pub fn init(locale: Locale) {
    *GLOBAL.write().unwrap_or_else(PoisonError::into_inner) = Some(locale);
}

/// The active locale (English until [`init`] is called).
pub fn current() -> Locale {
    OVERRIDE
        .get()
        .or_else(|| *GLOBAL.read().unwrap_or_else(PoisonError::into_inner))
        .unwrap_or_else(|| Locale::new(Lang::En))
}

/// The active language.
pub fn lang() -> Lang {
    current().lang
}

/// The text of the active language.
pub fn t() -> &'static Messages {
    current().messages
}

/// The languages whose keywords are accepted: the active one, then English.
pub fn keyword_languages() -> impl Iterator<Item = &'static Messages> {
    let active = lang();
    std::iter::once(active.messages()).chain((active != Lang::En).then(|| Lang::En.messages()))
}

/// Restores the previous thread locale when dropped.
#[must_use = "the locale is restored when the guard is dropped"]
pub struct ScopedLocale(Option<Locale>);

impl Drop for ScopedLocale {
    fn drop(&mut self) {
        OVERRIDE.set(self.0);
    }
}

/// Uses `lang` (with its customary formats) on this thread until the guard
/// is dropped. Meant for tests, which run in parallel threads.
pub fn scoped(lang: Lang) -> ScopedLocale {
    ScopedLocale(OVERRIDE.replace(Some(Locale::new(lang))))
}

/// Whether `value` takes the CLDR cardinal "one" form in `lang`, for the
/// languages whose names have only "one" and "other" forms: exactly 1, or
/// in French anything below 2 (`1,5 kilomètre`).
pub fn plural_is_one(lang: Lang, value: f64) -> bool {
    let value = value.abs();
    match lang {
        Lang::Fr => value < 2.0,
        _ => (value - 1.0).abs() < f64::EPSILON,
    }
}

/// Whether `name` written in lower case is `token` (already lower case).
pub fn is_lowercase_of(name: &str, token: &str) -> bool {
    name.chars().flat_map(char::to_lowercase).eq(token.chars())
}

/// Replaces the first `{}` of `template` with `a`.
pub fn fill(template: &str, a: impl std::fmt::Display) -> String {
    template.replacen("{}", &a.to_string(), 1)
}

/// Replaces the two `{}` of `template` with `a` and `b`, in order.
pub fn fill2(template: &str, a: impl std::fmt::Display, b: impl std::fmt::Display) -> String {
    fill(&fill(template, a), b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiation() {
        assert_eq!(Lang::from_tag("it-IT"), Some(Lang::It));
        assert_eq!(Lang::from_tag("PT_br"), Some(Lang::Pt));
        assert_eq!(Lang::from_tag("ja-JP"), None);
        assert_eq!(Lang::negotiate(["ja-JP", "de-AT", "en-US"]), Lang::De);
        assert_eq!(Lang::negotiate(["ja-JP"]), Lang::En);
        assert_eq!(Lang::negotiate([]), Lang::En);
    }

    #[test]
    fn scoped_locale_is_restored() {
        let outer = scoped(Lang::It);
        {
            let _inner = scoped(Lang::De);
            assert_eq!(lang(), Lang::De);
        }
        assert_eq!(lang(), Lang::It);
        drop(outer);
        assert_eq!(lang(), Lang::En);
    }

    #[test]
    fn keywords_include_english_once() {
        let _it = scoped(Lang::It);
        assert_eq!(keyword_languages().count(), 2);
        let _en = scoped(Lang::En);
        assert_eq!(keyword_languages().count(), 1);
    }

    /// Every template has the placeholders the code fills in, and every
    /// keyword list is lower case (the matchers compare lower-case text).
    #[test]
    fn translations_are_well_formed() {
        for lang in Lang::ALL {
            let m = lang.messages();
            let one = [
                ("files_scanning", m.files_scanning),
                ("weather_in", m.weather_in),
                ("weather_no_place", m.weather_no_place),
                ("rain_chance", m.rain_chance),
                ("rates_note", m.rates_note),
                ("settings.save_failed", m.settings.save_failed),
                ("settings.invalid_currency", m.settings.invalid_currency),
                ("filters.hint", m.filters.hint),
                ("filters.folder_hint", m.filters.folder_hint),
                ("filters.placeholder", m.filters.placeholder),
                ("snippets.deleted", m.snippets.deleted),
            ];
            for (name, template) in one {
                assert_eq!(template.matches("{}").count(), 1, "{lang:?} {name}");
            }
            assert_eq!(m.max_min.matches("{}").count(), 2, "{lang:?} max_min");
            assert_eq!(
                m.settings.invalid_number.matches("{}").count(),
                2,
                "{lang:?} settings.invalid_number"
            );
            let keywords = m
                .commands
                .iter()
                .flat_map(|c| c.keywords.iter())
                .chain(m.filters.kinds.iter().flat_map(|k| k.keywords.iter()))
                .chain(m.snippets.create.keywords)
                .chain(m.snippets.manage.keywords)
                .chain(m.weather_prefixes.iter().map(|(p, _)| p))
                .chain(m.weather_suffixes)
                .chain(m.weather_prepositions)
                .chain(m.connectors)
                .chain(m.percent_of);
            for keyword in keywords {
                assert_eq!(*keyword, keyword.to_lowercase(), "{lang:?}");
                assert!(!keyword.is_empty(), "{lang:?}");
            }
            assert!(m.conditions.iter().all(|c| !c.is_empty()), "{lang:?}");
            assert!(m.weekdays.iter().all(|c| !c.is_empty()), "{lang:?}");
        }
    }
}
