//! The options of the settings view. Each [`Setting`] edits one key of
//! `config.toml`: it knows how to show the value in the active language,
//! how to change it with the keyboard and how to validate typed text.

use std::path::PathBuf;

use crate::config::{Appearance, Config, IndexMode};
use crate::file_filter::FileKind;
use crate::hotkey::Hotkey;
use crate::i18n::{self, Lang};

/// Groups of options, one per table of `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    General,
    /// Which kinds of results are shown, like Spotlight's list.
    Results,
    /// Places left out of the file results.
    Exclusions,
    Files,
    Converter,
    Weather,
    /// The notes window.
    Notes,
    /// The timers window.
    Timers,
    /// The clipboard history.
    Clipboard,
    /// Keywords that open or search web sites.
    Quicklinks,
    /// Text translation (`traduci in inglese` + Tab).
    Translate,
    /// Places on a map (`mappa Colosseo`): the Geoapify key.
    Maps,
    /// GIF search (`gifs gatti`): the GIPHY key.
    Gifs,
    /// Emoji search (`emoji cuore`): the skin tone.
    Emoji,
    /// No options: the reference of every keyword of the launcher.
    Keywords,
}

impl Group {
    /// In the order of the view's category list (that of [`Setting::ALL`]).
    pub const ALL: [Self; 15] = [
        Self::General,
        Self::Results,
        Self::Exclusions,
        Self::Weather,
        Self::Files,
        Self::Converter,
        Self::Notes,
        Self::Timers,
        Self::Clipboard,
        Self::Quicklinks,
        Self::Translate,
        Self::Maps,
        Self::Gifs,
        Self::Emoji,
        Self::Keywords,
    ];

    /// The glyph beside the title in the category list.
    pub const fn icon(self) -> &'static str {
        match self {
            Self::General => "⚙️",
            Self::Results => "🔎",
            Self::Exclusions => "🚫",
            Self::Weather => "🌤️",
            Self::Files => "📁",
            Self::Converter => "🔄",
            Self::Notes => "📝",
            Self::Timers => "⏱️",
            Self::Clipboard => "📋",
            Self::Quicklinks => "🔗",
            Self::Translate => "🌐",
            Self::Maps => "📍",
            Self::Gifs => "🎞️",
            Self::Emoji => "😀",
            Self::Keywords => "🔤",
        }
    }

    /// The group's options, in the order of the view.
    pub fn settings(self) -> impl Iterator<Item = Setting> {
        Setting::ALL.into_iter().filter(move |s| s.group() == self)
    }

    /// The group's heading, in the active language.
    pub fn title(self) -> &'static str {
        let s = &i18n::t().settings;
        match self {
            Self::General => s.group_general,
            Self::Results => s.group_results,
            Self::Exclusions => s.group_exclusions,
            Self::Files => s.group_files,
            Self::Converter => s.group_converter,
            Self::Weather => s.group_weather,
            Self::Notes => crate::notes::text().section,
            Self::Timers => crate::timers::text().section,
            Self::Clipboard => crate::clipboard::text().section,
            Self::Quicklinks => crate::quicklinks::text().section,
            Self::Translate => crate::translate::text().section,
            Self::Maps => crate::maps::text().section,
            Self::Gifs => crate::gifs::SECTION,
            Self::Emoji => crate::emoji::SECTION,
            Self::Keywords => crate::keywords::text().section,
        }
    }
}

/// How an option is edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// On or off: <kbd>Enter</kbd> and the arrows flip it.
    Toggle,
    /// One of a few values: the arrows (and <kbd>Enter</kbd>) cycle them.
    Choice,
    /// Free text, typed in place.
    Text,
    /// A whole number: typed in place, or stepped with the arrows.
    Number { min: u64, max: u64, step: u64 },
    /// Several values typed in place, separated by `;`.
    List,
}

/// Why typed text was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    Hotkey,
    Number { min: u64, max: u64 },
    Currency(String),
}

impl Invalid {
    /// The message shown under the option, in the active language.
    pub fn message(&self) -> String {
        let s = &i18n::t().settings;
        match self {
            Self::Hotkey => s.invalid_hotkey.to_owned(),
            Self::Number { min, max } => i18n::fill2(s.invalid_number, min, max),
            Self::Currency(code) => i18n::fill(s.invalid_currency, code),
        }
    }
}

/// Every option of `config.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    Language,
    /// Light or dark windows.
    Appearance,
    Hotkey,
    MaxResultsPerSection,
    HideOnBlur,
    LaunchAtStartup,
    /// Windows Settings pages in the results.
    SystemSettingsEnabled,
    // The result categories (`results` table unless noted).
    ShowApplications,
    ShowGames,
    ShowCalculator,
    /// `flights.enabled`.
    FlightsEnabled,
    /// `stocks.enabled`.
    StocksEnabled,
    ShowClock,
    ShowWikipedia,
    ShowDictionary,
    ShowCommands,
    ShowSnippets,
    ShowNotes,
    ShowFolders,
    ShowDocuments,
    ShowPdf,
    ShowImages,
    ShowVideos,
    ShowMusic,
    ShowArchives,
    ShowOtherFiles,
    // Places hidden from the file results.
    ExcludeSystemFolders,
    ExcludeProgramFiles,
    ExcludeDevFolders,
    FilesEnabled,
    FilesMode,
    FilesScopes,
    FilesExclude,
    FilesRescanMinutes,
    FilesMaxResults,
    FilesMinQueryLen,
    FilesDebounceMs,
    FilesContents,
    ConverterEnabled,
    CurrencyRates,
    Currency,
    Currencies,
    WeatherEnabled,
    WeatherCity,
    NotesHotkey,
    NotesAlwaysOnTop,
    NotesSelectedText,
    TimersHotkey,
    TimersAlwaysOnTop,
    TimersSound,
    ClipboardEnabled,
    ClipboardRetention,
    ClipboardHotkey,
    ClipboardIgnoreApps,
    /// `quicklinks.enabled`.
    QuicklinksEnabled,
    TranslateEnabled,
    /// Shown masked: only its last characters.
    TranslateAzureKey,
    TranslateAzureRegion,
    /// `maps.enabled`.
    MapsEnabled,
    /// Shown masked: only its last characters.
    MapsGeoapifyKey,
    /// `gifs.enabled`.
    GifsEnabled,
    /// Shown masked: only its last characters.
    GifsGiphyKey,
    /// `emoji.enabled`.
    EmojiEnabled,
    EmojiSkinTone,
}

/// Separator of [`Kind::List`] values, as shown and as typed.
pub const LIST_SEPARATOR: &str = "; ";

impl Setting {
    /// In the order of the view, grouped.
    pub const ALL: [Self; 64] = [
        Self::Language,
        Self::Appearance,
        Self::Hotkey,
        Self::HideOnBlur,
        Self::LaunchAtStartup,
        Self::MaxResultsPerSection,
        // Results, in the order of the launcher's sections where it can.
        Self::ShowApplications,
        Self::ShowGames,
        Self::ShowCalculator,
        Self::ConverterEnabled,
        Self::WeatherEnabled,
        Self::FlightsEnabled,
        Self::StocksEnabled,
        Self::MapsEnabled,
        Self::GifsEnabled,
        Self::EmojiEnabled,
        Self::ShowClock,
        Self::ShowWikipedia,
        Self::ShowDictionary,
        Self::ShowCommands,
        Self::SystemSettingsEnabled,
        Self::ShowSnippets,
        Self::ShowNotes,
        Self::ShowFolders,
        Self::ShowDocuments,
        Self::ShowPdf,
        Self::ShowImages,
        Self::ShowVideos,
        Self::ShowMusic,
        Self::ShowArchives,
        Self::ShowOtherFiles,
        Self::FilesContents,
        Self::ExcludeSystemFolders,
        Self::ExcludeProgramFiles,
        Self::ExcludeDevFolders,
        Self::FilesExclude,
        Self::WeatherCity,
        Self::FilesEnabled,
        Self::FilesMode,
        Self::FilesScopes,
        Self::FilesRescanMinutes,
        Self::FilesMaxResults,
        Self::FilesMinQueryLen,
        Self::FilesDebounceMs,
        Self::CurrencyRates,
        Self::Currency,
        Self::Currencies,
        Self::NotesHotkey,
        Self::NotesAlwaysOnTop,
        Self::NotesSelectedText,
        Self::TimersHotkey,
        Self::TimersAlwaysOnTop,
        Self::TimersSound,
        Self::ClipboardEnabled,
        Self::ClipboardRetention,
        Self::ClipboardHotkey,
        Self::ClipboardIgnoreApps,
        Self::QuicklinksEnabled,
        Self::TranslateEnabled,
        Self::TranslateAzureKey,
        Self::TranslateAzureRegion,
        Self::MapsGeoapifyKey,
        Self::GifsGiphyKey,
        Self::EmojiSkinTone,
    ];

    /// The key in `config.toml`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::Appearance => "appearance",
            Self::Hotkey => "hotkey",
            Self::MaxResultsPerSection => "max_results_per_section",
            Self::HideOnBlur => "hide_on_blur",
            Self::LaunchAtStartup => "launch_at_startup",
            Self::SystemSettingsEnabled => "system_settings.enabled",
            Self::ShowApplications => "results.applications",
            Self::ShowGames => "results.games",
            Self::ShowCalculator => "results.calculator",
            Self::FlightsEnabled => "flights.enabled",
            Self::StocksEnabled => "stocks.enabled",
            Self::ShowClock => "results.clock",
            Self::ShowWikipedia => "results.wikipedia",
            Self::ShowDictionary => "results.dictionary",
            Self::ShowCommands => "results.commands",
            Self::ShowSnippets => "results.snippets",
            Self::ShowNotes => "results.notes",
            Self::ShowFolders => "results.folders",
            Self::ShowDocuments => "results.documents",
            Self::ShowPdf => "results.pdf",
            Self::ShowImages => "results.images",
            Self::ShowVideos => "results.videos",
            Self::ShowMusic => "results.music",
            Self::ShowArchives => "results.archives",
            Self::ShowOtherFiles => "results.other_files",
            Self::ExcludeSystemFolders => "file_search.exclude_system_folders",
            Self::ExcludeProgramFiles => "file_search.exclude_program_files",
            Self::ExcludeDevFolders => "file_search.exclude_dev_folders",
            Self::FilesEnabled => "file_search.enabled",
            Self::FilesMode => "file_search.mode",
            Self::FilesScopes => "file_search.scopes",
            Self::FilesExclude => "file_search.exclude",
            Self::FilesRescanMinutes => "file_search.rescan_minutes",
            Self::FilesMaxResults => "file_search.max_results",
            Self::FilesMinQueryLen => "file_search.min_query_len",
            Self::FilesDebounceMs => "file_search.debounce_ms",
            Self::FilesContents => "file_search.contents",
            Self::ConverterEnabled => "converter.enabled",
            Self::CurrencyRates => "converter.currency_rates",
            Self::Currency => "converter.currency",
            Self::Currencies => "converter.currencies",
            Self::WeatherEnabled => "weather.enabled",
            Self::WeatherCity => "weather.city",
            Self::NotesHotkey => "notes.hotkey",
            Self::NotesAlwaysOnTop => "notes.always_on_top",
            Self::NotesSelectedText => "notes.selected_text",
            Self::TimersHotkey => "timers.hotkey",
            Self::TimersAlwaysOnTop => "timers.always_on_top",
            Self::TimersSound => "timers.sound",
            Self::ClipboardEnabled => "clipboard.enabled",
            Self::ClipboardRetention => "clipboard.retention",
            Self::ClipboardHotkey => "clipboard.hotkey",
            Self::ClipboardIgnoreApps => "clipboard.ignore_apps",
            Self::QuicklinksEnabled => "quicklinks.enabled",
            Self::TranslateEnabled => "translate.enabled",
            Self::TranslateAzureKey => "translate.azure_key",
            Self::TranslateAzureRegion => "translate.azure_region",
            Self::MapsEnabled => "maps.enabled",
            Self::MapsGeoapifyKey => "maps.geoapify_key",
            Self::GifsEnabled => "gifs.enabled",
            Self::GifsGiphyKey => "gifs.giphy_key",
            Self::EmojiEnabled => "emoji.enabled",
            Self::EmojiSkinTone => "emoji.skin_tone",
        }
    }

    /// The group the option is listed under.
    pub const fn group(self) -> Group {
        match self {
            Self::Language
            | Self::Appearance
            | Self::Hotkey
            | Self::MaxResultsPerSection
            | Self::HideOnBlur
            | Self::LaunchAtStartup => Group::General,
            Self::ShowApplications
            | Self::ShowGames
            | Self::ShowCalculator
            | Self::ConverterEnabled
            | Self::WeatherEnabled
            | Self::FlightsEnabled
            | Self::StocksEnabled
            | Self::MapsEnabled
            | Self::GifsEnabled
            | Self::EmojiEnabled
            | Self::ShowClock
            | Self::ShowWikipedia
            | Self::ShowDictionary
            | Self::ShowCommands
            | Self::SystemSettingsEnabled
            | Self::ShowSnippets
            | Self::ShowNotes
            | Self::ShowFolders
            | Self::ShowDocuments
            | Self::ShowPdf
            | Self::ShowImages
            | Self::ShowVideos
            | Self::ShowMusic
            | Self::ShowArchives
            | Self::ShowOtherFiles
            | Self::FilesContents => Group::Results,
            Self::ExcludeSystemFolders
            | Self::ExcludeProgramFiles
            | Self::ExcludeDevFolders
            | Self::FilesExclude => Group::Exclusions,
            Self::FilesEnabled
            | Self::FilesMode
            | Self::FilesScopes
            | Self::FilesRescanMinutes
            | Self::FilesMaxResults
            | Self::FilesMinQueryLen
            | Self::FilesDebounceMs => Group::Files,
            Self::CurrencyRates | Self::Currency | Self::Currencies => Group::Converter,
            Self::WeatherCity => Group::Weather,
            Self::NotesHotkey | Self::NotesAlwaysOnTop | Self::NotesSelectedText => Group::Notes,
            Self::TimersHotkey | Self::TimersAlwaysOnTop | Self::TimersSound => Group::Timers,
            Self::ClipboardEnabled
            | Self::ClipboardRetention
            | Self::ClipboardHotkey
            | Self::ClipboardIgnoreApps => Group::Clipboard,
            Self::QuicklinksEnabled => Group::Quicklinks,
            Self::TranslateEnabled | Self::TranslateAzureKey | Self::TranslateAzureRegion => {
                Group::Translate
            }
            Self::MapsGeoapifyKey => Group::Maps,
            Self::GifsGiphyKey => Group::Gifs,
            Self::EmojiSkinTone => Group::Emoji,
        }
    }

    /// How the option is edited: toggle, choice, text, number or list.
    pub const fn kind(self) -> Kind {
        match self {
            Self::HideOnBlur
            | Self::LaunchAtStartup
            | Self::FilesEnabled
            | Self::CurrencyRates
            | Self::ShowApplications
            | Self::ShowGames
            | Self::ShowCalculator
            | Self::ConverterEnabled
            | Self::WeatherEnabled
            | Self::FlightsEnabled
            | Self::StocksEnabled
            | Self::MapsEnabled
            | Self::GifsEnabled
            | Self::EmojiEnabled
            | Self::ShowClock
            | Self::ShowWikipedia
            | Self::ShowDictionary
            | Self::ShowCommands
            | Self::SystemSettingsEnabled
            | Self::ShowSnippets
            | Self::ShowNotes
            | Self::NotesAlwaysOnTop
            | Self::NotesSelectedText
            | Self::TimersAlwaysOnTop
            | Self::ShowFolders
            | Self::ShowDocuments
            | Self::ShowPdf
            | Self::ShowImages
            | Self::ShowVideos
            | Self::ShowMusic
            | Self::ShowArchives
            | Self::ShowOtherFiles
            | Self::FilesContents
            | Self::ExcludeSystemFolders
            | Self::ExcludeProgramFiles
            | Self::ExcludeDevFolders
            | Self::ClipboardEnabled
            | Self::QuicklinksEnabled
            | Self::TranslateEnabled => Kind::Toggle,
            Self::Language
            | Self::Appearance
            | Self::FilesMode
            | Self::TimersSound
            | Self::ClipboardRetention
            | Self::EmojiSkinTone => Kind::Choice,
            Self::Hotkey
            | Self::NotesHotkey
            | Self::TimersHotkey
            | Self::ClipboardHotkey
            | Self::Currency
            | Self::WeatherCity
            | Self::TranslateAzureKey
            | Self::TranslateAzureRegion
            | Self::MapsGeoapifyKey
            | Self::GifsGiphyKey => Kind::Text,
            Self::FilesScopes
            | Self::FilesExclude
            | Self::Currencies
            | Self::ClipboardIgnoreApps => Kind::List,
            Self::MaxResultsPerSection => Kind::Number {
                min: 1,
                max: 20,
                step: 1,
            },
            Self::FilesRescanMinutes => Kind::Number {
                min: 1,
                max: 1440,
                step: 5,
            },
            Self::FilesMaxResults => Kind::Number {
                min: 1,
                max: 50,
                step: 1,
            },
            Self::FilesMinQueryLen => Kind::Number {
                min: 1,
                max: 10,
                step: 1,
            },
            Self::FilesDebounceMs => Kind::Number {
                min: 0,
                max: 1000,
                step: 10,
            },
        }
    }

    /// One of the result categories of [`Group::Results`].
    pub const fn is_category(self) -> bool {
        matches!(self.group(), Group::Results)
    }

    /// One of the switches of [`Group::Exclusions`].
    pub const fn is_exclusion(self) -> bool {
        matches!(
            self,
            Self::ExcludeSystemFolders | Self::ExcludeProgramFiles | Self::ExcludeDevFolders
        )
    }

    /// Options read only at startup: the file index is built once.
    pub const fn needs_restart(self) -> bool {
        matches!(
            self,
            Self::FilesEnabled
                | Self::FilesMode
                | Self::FilesScopes
                | Self::FilesExclude
                | Self::FilesRescanMinutes
        )
    }

    /// The option's name, in the active language.
    pub fn label(self) -> &'static str {
        let s = &i18n::t().settings;
        match self {
            Self::Language => s.language,
            Self::Appearance => s.appearance,
            Self::Hotkey => s.hotkey,
            Self::MaxResultsPerSection => s.max_results_per_section,
            Self::HideOnBlur => s.hide_on_blur,
            Self::LaunchAtStartup => s.launch_at_startup,
            Self::SystemSettingsEnabled => i18n::t().system_settings.section,
            Self::ShowApplications => i18n::t().section_applications,
            Self::ShowGames => crate::games::text().section,
            Self::ShowCalculator => i18n::t().section_calculator,
            Self::FlightsEnabled => crate::flight::text().section,
            Self::StocksEnabled => crate::stocks::text().section,
            Self::ShowClock => crate::world_clock::text().section,
            Self::ShowWikipedia => crate::wiki::text().section,
            Self::ShowDictionary => crate::dictionary::text().section,
            Self::ShowCommands => i18n::t().section_commands,
            Self::ShowSnippets => i18n::t().snippets.section,
            Self::ShowNotes => crate::notes::text().section,
            Self::ShowFolders => i18n::t().section_folders,
            Self::ShowDocuments => FileKind::Documents.label(),
            Self::ShowPdf => "PDF",
            Self::ShowImages => FileKind::Images.label(),
            Self::ShowVideos => FileKind::Videos.label(),
            Self::ShowMusic => FileKind::Audio.label(),
            Self::ShowArchives => FileKind::Archives.label(),
            Self::ShowOtherFiles => s.other_files,
            Self::ExcludeSystemFolders => s.exclude_system_folders,
            Self::ExcludeProgramFiles => s.exclude_program_files,
            Self::ExcludeDevFolders => s.exclude_dev_folders,
            Self::FilesEnabled => s.files_enabled,
            Self::FilesMode => s.files_mode,
            Self::FilesScopes => s.files_scopes,
            Self::FilesExclude => s.files_exclude,
            Self::FilesRescanMinutes => s.files_rescan_minutes,
            Self::FilesMaxResults => s.files_max_results,
            Self::FilesMinQueryLen => s.files_min_query_len,
            Self::FilesDebounceMs => s.files_debounce_ms,
            Self::FilesContents => i18n::t().section_contents,
            Self::ConverterEnabled => s.group_converter,
            Self::CurrencyRates => s.currency_rates,
            Self::Currency => s.currency,
            Self::Currencies => s.currencies,
            Self::WeatherEnabled => i18n::t().section_weather,
            Self::WeatherCity => s.weather_city,
            Self::NotesHotkey => crate::notes::text().hotkey,
            Self::NotesAlwaysOnTop | Self::TimersAlwaysOnTop => crate::notes::text().always_on_top,
            Self::NotesSelectedText => crate::notes::text().selected_text,
            Self::TimersHotkey => crate::timers::text().hotkey,
            Self::TimersSound => crate::timers::text().sound,
            Self::ClipboardEnabled => crate::clipboard::text().section,
            Self::ClipboardRetention => crate::clipboard::text().retention,
            Self::ClipboardHotkey => crate::clipboard::text().hotkey,
            Self::ClipboardIgnoreApps => crate::clipboard::text().ignore_apps,
            Self::QuicklinksEnabled => crate::quicklinks::text().section,
            Self::TranslateEnabled => crate::translate::text().section,
            Self::TranslateAzureKey => crate::translate::text().key_label,
            Self::TranslateAzureRegion => crate::translate::text().region_label,
            Self::MapsEnabled => crate::maps::text().section,
            Self::MapsGeoapifyKey => crate::maps::text().key_label,
            Self::GifsEnabled => crate::gifs::SECTION,
            Self::GifsGiphyKey => crate::gifs::text().key_label,
            Self::EmojiEnabled => crate::emoji::SECTION,
            Self::EmojiSkinTone => crate::emoji::text().skin_tone,
        }
    }

    /// The current value of a toggle.
    pub fn is_on(self, config: &Config) -> Option<bool> {
        Some(match self {
            Self::HideOnBlur => config.hide_on_blur,
            Self::LaunchAtStartup => config.launch_at_startup,
            Self::SystemSettingsEnabled => config.system_settings.enabled,
            Self::FilesEnabled => config.file_search.enabled,
            Self::FilesContents => config.file_search.contents,
            Self::ConverterEnabled => config.converter.enabled,
            Self::CurrencyRates => config.converter.currency_rates,
            Self::WeatherEnabled => config.weather.enabled,
            Self::FlightsEnabled => config.flights.enabled,
            Self::StocksEnabled => config.stocks.enabled,
            Self::MapsEnabled => config.maps.enabled,
            Self::GifsEnabled => config.gifs.enabled,
            Self::EmojiEnabled => config.emoji.enabled,
            Self::ShowApplications => config.results.applications,
            Self::ShowGames => config.results.games,
            Self::ShowCalculator => config.results.calculator,
            Self::ShowClock => config.results.clock,
            Self::ShowWikipedia => config.results.wikipedia,
            Self::ShowDictionary => config.results.dictionary,
            Self::ShowCommands => config.results.commands,
            Self::ShowSnippets => config.results.snippets,
            Self::ShowNotes => config.results.notes,
            Self::NotesAlwaysOnTop => config.notes.always_on_top,
            Self::NotesSelectedText => config.notes.selected_text,
            Self::TimersAlwaysOnTop => config.timers.always_on_top,
            Self::ShowFolders => config.results.folders,
            Self::ShowDocuments => config.results.documents,
            Self::ShowPdf => config.results.pdf,
            Self::ShowImages => config.results.images,
            Self::ShowVideos => config.results.videos,
            Self::ShowMusic => config.results.music,
            Self::ShowArchives => config.results.archives,
            Self::ShowOtherFiles => config.results.other_files,
            Self::ExcludeSystemFolders => config.file_search.exclude_system_folders,
            Self::ExcludeProgramFiles => config.file_search.exclude_program_files,
            Self::ExcludeDevFolders => config.file_search.exclude_dev_folders,
            Self::ClipboardEnabled => config.clipboard.enabled,
            Self::QuicklinksEnabled => config.quicklinks.enabled,
            Self::TranslateEnabled => config.translate.enabled,
            _ => return None,
        })
    }

    fn toggle_mut(self, config: &mut Config) -> Option<&mut bool> {
        Some(match self {
            Self::HideOnBlur => &mut config.hide_on_blur,
            Self::LaunchAtStartup => &mut config.launch_at_startup,
            Self::SystemSettingsEnabled => &mut config.system_settings.enabled,
            Self::FilesEnabled => &mut config.file_search.enabled,
            Self::FilesContents => &mut config.file_search.contents,
            Self::ConverterEnabled => &mut config.converter.enabled,
            Self::CurrencyRates => &mut config.converter.currency_rates,
            Self::WeatherEnabled => &mut config.weather.enabled,
            Self::FlightsEnabled => &mut config.flights.enabled,
            Self::StocksEnabled => &mut config.stocks.enabled,
            Self::MapsEnabled => &mut config.maps.enabled,
            Self::GifsEnabled => &mut config.gifs.enabled,
            Self::EmojiEnabled => &mut config.emoji.enabled,
            Self::ShowApplications => &mut config.results.applications,
            Self::ShowGames => &mut config.results.games,
            Self::ShowCalculator => &mut config.results.calculator,
            Self::ShowClock => &mut config.results.clock,
            Self::ShowWikipedia => &mut config.results.wikipedia,
            Self::ShowDictionary => &mut config.results.dictionary,
            Self::ShowCommands => &mut config.results.commands,
            Self::ShowSnippets => &mut config.results.snippets,
            Self::ShowNotes => &mut config.results.notes,
            Self::NotesAlwaysOnTop => &mut config.notes.always_on_top,
            Self::NotesSelectedText => &mut config.notes.selected_text,
            Self::TimersAlwaysOnTop => &mut config.timers.always_on_top,
            Self::ShowFolders => &mut config.results.folders,
            Self::ShowDocuments => &mut config.results.documents,
            Self::ShowPdf => &mut config.results.pdf,
            Self::ShowImages => &mut config.results.images,
            Self::ShowVideos => &mut config.results.videos,
            Self::ShowMusic => &mut config.results.music,
            Self::ShowArchives => &mut config.results.archives,
            Self::ShowOtherFiles => &mut config.results.other_files,
            Self::ExcludeSystemFolders => &mut config.file_search.exclude_system_folders,
            Self::ExcludeProgramFiles => &mut config.file_search.exclude_program_files,
            Self::ExcludeDevFolders => &mut config.file_search.exclude_dev_folders,
            Self::ClipboardEnabled => &mut config.clipboard.enabled,
            Self::QuicklinksEnabled => &mut config.quicklinks.enabled,
            Self::TranslateEnabled => &mut config.translate.enabled,
            _ => return None,
        })
    }

    fn number(self, config: &Config) -> Option<u64> {
        let as_u64 = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        Some(match self {
            Self::MaxResultsPerSection => as_u64(config.max_results_per_section),
            Self::FilesRescanMinutes => config.file_search.rescan_minutes,
            Self::FilesMaxResults => as_u64(config.file_search.max_results),
            Self::FilesMinQueryLen => as_u64(config.file_search.min_query_len),
            Self::FilesDebounceMs => config.file_search.debounce_ms,
            _ => return None,
        })
    }

    fn set_number(self, config: &mut Config, n: u64) {
        let as_usize = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
        match self {
            Self::MaxResultsPerSection => config.max_results_per_section = as_usize(n),
            Self::FilesRescanMinutes => config.file_search.rescan_minutes = n,
            Self::FilesMaxResults => config.file_search.max_results = as_usize(n),
            Self::FilesMinQueryLen => config.file_search.min_query_len = as_usize(n),
            Self::FilesDebounceMs => config.file_search.debounce_ms = n,
            _ => {}
        }
    }

    /// The value as shown in the view, in the active language.
    pub fn display(self, config: &Config) -> String {
        let s = &i18n::t().settings;
        if let Some(on) = self.is_on(config) {
            return if on { s.on } else { s.off }.to_owned();
        }
        if let Some(n) = self.number(config) {
            return i18n::format_integer(n);
        }
        match self {
            Self::Language => match Lang::from_tag(&config.language)
                .filter(|_| config.language_override().is_some())
            {
                Some(lang) => lang.messages().name.to_owned(),
                None => s.language_auto.to_owned(),
            },
            Self::Appearance => match config.appearance {
                Appearance::System => s.appearance_system,
                Appearance::Light => s.appearance_light,
                Appearance::Dark => s.appearance_dark,
            }
            .to_owned(),
            Self::FilesMode => match config.file_search.mode {
                IndexMode::Auto => s.mode_auto,
                IndexMode::Walk => s.mode_walk,
            }
            .to_owned(),
            Self::FilesScopes if config.file_search.scopes.is_empty() => s.all_drives.to_owned(),
            Self::TimersSound => sound_name(&config.timers.sound).to_owned(),
            Self::ClipboardRetention => config.clipboard.retention.label().to_owned(),
            Self::EmojiSkinTone => config.emoji.skin_tone.label(),
            Self::TranslateAzureKey if !config.translate.azure_key.is_blank() => {
                masked(config.translate.azure_key.expose())
            }
            Self::MapsGeoapifyKey if !config.maps.geoapify_key.is_blank() => {
                masked(config.maps.geoapify_key.expose())
            }
            Self::GifsGiphyKey if !config.gifs.giphy_key.is_blank() => {
                masked(config.gifs.giphy_key.expose())
            }
            _ => {
                let text = self.edit_text(config);
                if text.trim().is_empty() {
                    s.none.to_owned()
                } else {
                    text
                }
            }
        }
    }

    /// The value as raw text, for typing in place.
    pub fn edit_text(self, config: &Config) -> String {
        if let Some(n) = self.number(config) {
            return n.to_string();
        }
        match self {
            Self::Hotkey => config.hotkey.clone(),
            Self::NotesHotkey => config.notes.hotkey.clone(),
            Self::TimersHotkey => config.timers.hotkey.clone(),
            Self::ClipboardHotkey => config.clipboard.hotkey.clone(),
            Self::Currency => config.converter.currency.clone(),
            Self::WeatherCity => config.weather.city.clone(),
            Self::TranslateAzureKey => config.translate.azure_key.expose().to_owned(),
            Self::TranslateAzureRegion => config.translate.azure_region.clone(),
            Self::MapsGeoapifyKey => config.maps.geoapify_key.expose().to_owned(),
            Self::GifsGiphyKey => config.gifs.giphy_key.expose().to_owned(),
            Self::FilesScopes => config
                .file_search
                .scopes
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(LIST_SEPARATOR),
            Self::FilesExclude => config.file_search.exclude.join(LIST_SEPARATOR),
            Self::Currencies => config.converter.currencies.join(LIST_SEPARATOR),
            Self::ClipboardIgnoreApps => config.clipboard.ignore_apps.join(LIST_SEPARATOR),
            _ => String::new(),
        }
    }

    /// Flips a toggle, moves a choice to the next (or previous) value, or
    /// steps a number. Text and lists are left alone. Returns whether the
    /// configuration changed.
    pub fn step(self, config: &mut Config, forward: bool) -> bool {
        if let Some(on) = self.toggle_mut(config) {
            *on = !*on;
            return true;
        }
        match self.kind() {
            Kind::Number { min, max, step } => {
                let Some(old) = self.number(config) else {
                    return false;
                };
                let new = if forward {
                    old.saturating_add(step).min(max)
                } else {
                    old.saturating_sub(step).max(min)
                }
                .clamp(min, max);
                self.set_number(config, new);
                new != old
            }
            Kind::Choice => {
                match self {
                    Self::Language => {
                        // "auto", then every language.
                        let codes: Vec<&str> = std::iter::once("auto")
                            .chain(Lang::ALL.iter().map(|l| l.code()))
                            .collect();
                        let current = config
                            .language_override()
                            .and_then(|lang| Lang::ALL.iter().position(|l| *l == lang))
                            .map_or(0, |i| i + 1);
                        let next = cycle(current, codes.len(), forward);
                        codes[next].clone_into(&mut config.language);
                    }
                    Self::Appearance => {
                        let all = Appearance::ALL;
                        let current = all.iter().position(|a| *a == config.appearance);
                        config.appearance = all[cycle(current.unwrap_or(0), all.len(), forward)];
                    }
                    Self::TimersSound => {
                        let sounds = crate::timers::SOUNDS;
                        let current = sounds
                            .iter()
                            .position(|s| s.eq_ignore_ascii_case(&config.timers.sound))
                            .unwrap_or(0);
                        sounds[cycle(current, sounds.len(), forward)]
                            .clone_into(&mut config.timers.sound);
                    }
                    Self::ClipboardRetention => {
                        let all = crate::clipboard::Retention::ALL;
                        let current = all.iter().position(|r| *r == config.clipboard.retention);
                        config.clipboard.retention =
                            all[cycle(current.unwrap_or(0), all.len(), forward)];
                    }
                    Self::EmojiSkinTone => {
                        let all = crate::emoji::SkinTone::ALL;
                        let current = all.iter().position(|t| *t == config.emoji.skin_tone);
                        config.emoji.skin_tone =
                            all[cycle(current.unwrap_or(0), all.len(), forward)];
                    }
                    Self::FilesMode => {
                        config.file_search.mode = match config.file_search.mode {
                            IndexMode::Auto => IndexMode::Walk,
                            IndexMode::Walk => IndexMode::Auto,
                        };
                    }
                    _ => return false,
                }
                true
            }
            _ => false,
        }
    }

    /// Validates `text` and stores it.
    pub fn set_text(self, config: &mut Config, text: &str) -> Result<(), Invalid> {
        let text = text.trim();
        if let Kind::Number { min, max, .. } = self.kind() {
            let n: u64 = text
                .parse()
                .ok()
                .filter(|n| (min..=max).contains(n))
                .ok_or(Invalid::Number { min, max })?;
            self.set_number(config, n);
            return Ok(());
        }
        match self {
            Self::Hotkey => {
                text.parse::<Hotkey>().map_err(|_| Invalid::Hotkey)?;
                config.hotkey = text.to_ascii_lowercase();
            }
            Self::NotesHotkey => {
                // Empty: no shortcut.
                if !text.is_empty() {
                    text.parse::<Hotkey>().map_err(|_| Invalid::Hotkey)?;
                }
                config.notes.hotkey = text.to_ascii_lowercase();
            }
            Self::TimersHotkey => {
                // Empty: no shortcut.
                if !text.is_empty() {
                    text.parse::<Hotkey>().map_err(|_| Invalid::Hotkey)?;
                }
                config.timers.hotkey = text.to_ascii_lowercase();
            }
            Self::ClipboardHotkey => {
                // Empty: no shortcut.
                if !text.is_empty() {
                    text.parse::<Hotkey>().map_err(|_| Invalid::Hotkey)?;
                }
                config.clipboard.hotkey = text.to_ascii_lowercase();
            }
            Self::ClipboardIgnoreApps => config.clipboard.ignore_apps = list(text).collect(),
            Self::Currency => config.converter.currency = currency_code(text)?,
            Self::Currencies => {
                let mut codes = Vec::new();
                for part in text.split([';', ',', ' ']).filter(|p| !p.trim().is_empty()) {
                    let code = currency_code(part)?;
                    if !codes.contains(&code) {
                        codes.push(code);
                    }
                }
                config.converter.currencies = codes;
            }
            Self::WeatherCity => text.clone_into(&mut config.weather.city),
            Self::TranslateAzureKey => config.translate.azure_key = text.into(),
            Self::MapsGeoapifyKey => config.maps.geoapify_key = text.into(),
            Self::GifsGiphyKey => config.gifs.giphy_key = text.into(),
            Self::TranslateAzureRegion => {
                // `West Europe` as typed in the portal is `westeurope`.
                config.translate.azure_region = text.replace(' ', "").to_ascii_lowercase();
            }
            Self::FilesScopes => {
                config.file_search.scopes = list(text).map(PathBuf::from).collect();
            }
            Self::FilesExclude => config.file_search.exclude = list(text).collect(),
            _ => {}
        }
        Ok(())
    }
}

/// A secret as shown: `••••••3f9a`.
fn masked(secret: &str) -> String {
    let secret = secret.trim();
    let tail: String = secret
        .chars()
        .skip(secret.chars().count().saturating_sub(4))
        .collect();
    format!("••••••{tail}")
}

/// The name of a sound of [`crate::timers::SOUNDS`] as shown.
fn sound_name(sound: &str) -> &str {
    if sound.eq_ignore_ascii_case("default") || sound.trim().is_empty() {
        crate::timers::text().sound_default
    } else {
        sound
    }
}

fn cycle(current: usize, len: usize, forward: bool) -> usize {
    if forward {
        (current + 1) % len
    } else {
        (current + len - 1) % len
    }
}

/// The `;`-separated, non-empty values of a list.
fn list(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
}

/// A three-letter ISO 4217 code, upper case.
fn currency_code(text: &str) -> Result<String, Invalid> {
    let code = text.trim();
    if code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic()) {
        Ok(code.to_ascii_uppercase())
    } else {
        Err(Invalid::Currency(code.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::scoped;

    #[test]
    fn every_option_has_a_label_and_a_unique_key() {
        for lang in Lang::ALL {
            let _locale = scoped(lang);
            for setting in Setting::ALL {
                assert!(!setting.label().is_empty(), "{lang:?} {setting:?}");
                assert!(!setting.group().title().is_empty(), "{lang:?} {setting:?}");
            }
        }
        let mut keys: Vec<_> = Setting::ALL.iter().map(|s| s.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Setting::ALL.len());
    }

    /// The view lists the options group by group.
    #[test]
    fn groups_are_contiguous() {
        let mut seen = Vec::new();
        for setting in Setting::ALL {
            let group = setting.group();
            if seen.last() != Some(&group) {
                assert!(!seen.contains(&group), "{group:?}");
                seen.push(group);
            }
        }
        // The category list shows every group once, in that order, and
        // ends with the keyword reference, which has no options.
        let (keywords, options) = Group::ALL.split_last().unwrap();
        assert_eq!(seen, options);
        assert!(options.iter().all(|g| g.settings().next().is_some()));
        assert_eq!(keywords.settings().count(), 0);
    }

    /// Every result category and exclusion is a switch that edits its own
    /// value: flipping one changes that key alone.
    #[test]
    fn categories_and_exclusions_are_independent_switches() {
        let switches: Vec<_> = Setting::ALL
            .into_iter()
            .filter(|s| s.is_category() || s.is_exclusion())
            .collect();
        assert_eq!(switches.len(), 29);
        for setting in &switches {
            let mut config = Config::default();
            let before = setting.is_on(&config).unwrap();
            assert!(setting.step(&mut config, true));
            assert_eq!(setting.is_on(&config), Some(!before), "{setting:?}");
            for other in &switches {
                if other != setting {
                    assert_eq!(
                        other.is_on(&config),
                        other.is_on(&Config::default()),
                        "{setting:?} changed {other:?}"
                    );
                }
            }
            assert!(!setting.needs_restart(), "{setting:?}");
        }
        let _it = scoped(Lang::It);
        assert_eq!(Setting::ShowMusic.label(), "Musica");
        assert_eq!(Group::Results.title(), "Risultati della ricerca");
    }

    #[test]
    fn toggles_and_choices() {
        let _it = scoped(Lang::It);
        let mut config = Config::default();
        assert_eq!(Setting::HideOnBlur.display(&config), "Attivo");
        assert!(Setting::HideOnBlur.step(&mut config, true));
        assert!(!config.hide_on_blur);
        assert_eq!(Setting::HideOnBlur.display(&config), "Disattivo");

        assert_eq!(
            Setting::Language.display(&config),
            "Automatica (lingua di Windows)"
        );
        Setting::Language.step(&mut config, true);
        assert_eq!(config.language, "bg");
        Setting::Language.step(&mut config, false);
        Setting::Language.step(&mut config, false);
        assert_eq!(config.language, "sv");
        assert_eq!(Setting::Language.display(&config), "Svenska");
        // An unsupported code counts as "auto".
        config.language = "xx".to_owned();
        assert_eq!(
            Setting::Language.display(&config),
            "Automatica (lingua di Windows)"
        );

        Setting::FilesMode.step(&mut config, true);
        assert_eq!(config.file_search.mode, IndexMode::Walk);

        assert_eq!(Setting::Appearance.display(&config), "Sistema");
        assert!(Setting::Appearance.step(&mut config, true));
        assert_eq!(config.appearance, Appearance::Light);
        assert_eq!(Setting::Appearance.display(&config), "Chiaro");
        Setting::Appearance.step(&mut config, false);
        Setting::Appearance.step(&mut config, false);
        assert_eq!(config.appearance, Appearance::Dark);
        assert_eq!(Setting::Appearance.display(&config), "Scuro");
        assert!(!Setting::Appearance.needs_restart());
    }

    #[test]
    fn numbers_step_within_their_range() {
        let mut config = Config {
            max_results_per_section: 20,
            ..Config::default()
        };
        assert!(!Setting::MaxResultsPerSection.step(&mut config, true));
        assert!(Setting::MaxResultsPerSection.step(&mut config, false));
        assert_eq!(config.max_results_per_section, 19);
        config.file_search.debounce_ms = 5;
        Setting::FilesDebounceMs.step(&mut config, false);
        assert_eq!(config.file_search.debounce_ms, 0);
        assert_eq!(
            Setting::FilesMaxResults.set_text(&mut config, "99"),
            Err(Invalid::Number { min: 1, max: 50 })
        );
        assert_eq!(
            Setting::FilesMaxResults.set_text(&mut config, " 30 "),
            Ok(())
        );
        assert_eq!(config.file_search.max_results, 30);
    }

    #[test]
    fn text_is_validated() {
        let _it = scoped(Lang::It);
        let mut config = Config::default();
        assert_eq!(
            Setting::Hotkey.set_text(&mut config, "q"),
            Err(Invalid::Hotkey)
        );
        Setting::Hotkey
            .set_text(&mut config, "Ctrl+Shift+K")
            .unwrap();
        assert_eq!(config.hotkey, "ctrl+shift+k");

        let error = Setting::Currencies
            .set_text(&mut config, "usd, gbp; euro")
            .unwrap_err();
        assert_eq!(error.message(), "Codice valuta non valido: euro");
        Setting::Currencies
            .set_text(&mut config, "usd, gbp; chf usd")
            .unwrap();
        assert_eq!(config.converter.currencies, ["USD", "GBP", "CHF"]);
        assert_eq!(Setting::Currencies.display(&config), "USD; GBP; CHF");

        Setting::WeatherCity
            .set_text(&mut config, "  Milano ")
            .unwrap();
        assert_eq!(config.weather.city, "Milano");
        Setting::WeatherCity.set_text(&mut config, "").unwrap();
        assert_eq!(Setting::WeatherCity.display(&config), "Nessuno");
    }

    #[test]
    fn lists() {
        let _it = scoped(Lang::It);
        let mut config = Config::default();
        assert_eq!(Setting::FilesScopes.display(&config), "Tutti i dischi");
        Setting::FilesScopes
            .set_text(&mut config, r"C:\Users\mario; ; D:\Progetti")
            .unwrap();
        assert_eq!(
            config.file_search.scopes,
            [
                PathBuf::from(r"C:\Users\mario"),
                PathBuf::from(r"D:\Progetti")
            ]
        );
        assert_eq!(
            Setting::FilesScopes.edit_text(&config),
            r"C:\Users\mario; D:\Progetti"
        );
        let mut round_trip = config.clone();
        let text = Setting::FilesExclude.edit_text(&config);
        Setting::FilesExclude
            .set_text(&mut round_trip, &text)
            .unwrap();
        assert_eq!(round_trip, config);
    }
}
