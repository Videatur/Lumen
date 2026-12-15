//! The shape of a translation.

use super::NumberFormat;

/// Name and search keywords of a system command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandText {
    pub title: &'static str,
    /// Extra lower-case words the command can be found by.
    pub keywords: &'static [&'static str],
}

/// Weather conditions with a description of their own (grouped WMO codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Clear,
    MainlyClear,
    PartlyCloudy,
    Overcast,
    Fog,
    RimeFog,
    LightDrizzle,
    Drizzle,
    DenseDrizzle,
    FreezingDrizzle,
    LightRain,
    Rain,
    HeavyRain,
    FreezingRain,
    LightSnow,
    Snow,
    HeavySnow,
    SnowGrains,
    LightShowers,
    Showers,
    ViolentShowers,
    SnowShowers,
    Thunderstorm,
    ThunderstormHail,
    Unknown,
}

impl Condition {
    /// Number of conditions.
    pub const COUNT: usize = 25;

    /// The condition of a WMO weather code.
    pub const fn from_wmo(code: u8) -> Self {
        match code {
            0 => Self::Clear,
            1 => Self::MainlyClear,
            2 => Self::PartlyCloudy,
            3 => Self::Overcast,
            45 => Self::Fog,
            48 => Self::RimeFog,
            51 => Self::LightDrizzle,
            53 => Self::Drizzle,
            55 => Self::DenseDrizzle,
            56 | 57 => Self::FreezingDrizzle,
            61 => Self::LightRain,
            63 => Self::Rain,
            65 => Self::HeavyRain,
            66 | 67 => Self::FreezingRain,
            71 => Self::LightSnow,
            73 => Self::Snow,
            75 => Self::HeavySnow,
            77 => Self::SnowGrains,
            80 => Self::LightShowers,
            81 => Self::Showers,
            82 => Self::ViolentShowers,
            85 | 86 => Self::SnowShowers,
            95 => Self::Thunderstorm,
            96 | 99 => Self::ThunderstormHail,
            _ => Self::Unknown,
        }
    }
}

/// All the text of one language. `{}` marks where a value is inserted
/// (see [`super::fill`]).
#[derive(Debug, PartialEq, Eq)]
pub struct Messages {
    /// The language's own name ("Italiano").
    pub name: &'static str,
    pub number: NumberFormat,
    /// Short date, Windows notation (`dd/MM/yyyy`).
    pub date: &'static str,
    /// Short time, Windows notation (`HH:mm`).
    pub time: &'static str,

    // Search bar and footer.
    pub placeholder: &'static str,
    pub footer: &'static str,
    pub confirm_again: &'static str,
    pub indexing_apps: &'static str,
    pub files_starting: &'static str,
    /// "Indicizzazione… {} file".
    pub files_scanning: &'static str,
    pub files_failed: &'static str,

    // Section titles.
    pub top_hit: &'static str,
    pub section_calculator: &'static str,
    pub section_weather: &'static str,
    pub section_applications: &'static str,
    pub section_commands: &'static str,
    pub section_folders: &'static str,
    pub section_files: &'static str,
    /// Files found by their contents (Windows Search).
    pub section_contents: &'static str,
    pub section_web: &'static str,

    // Action hints next to the selection.
    pub action_open: &'static str,
    pub action_reveal: &'static str,
    pub action_open_in_browser: &'static str,
    pub action_copy: &'static str,
    /// Ctrl+Enter on a conversion: copies the number alone, without the unit.
    pub action_copy_number: &'static str,
    pub action_run: &'static str,

    // Result rows and preview subtitles.
    pub open_address: &'static str,
    pub open_folder: &'static str,
    pub open_file: &'static str,
    pub application: &'static str,
    pub store_app: &'static str,
    pub folder: &'static str,
    pub file: &'static str,
    pub system_command: &'static str,
    pub system_command_confirm: &'static str,

    // Preview labels.
    pub label_version: &'static str,
    pub label_size: &'static str,
    pub label_created: &'static str,
    pub label_modified: &'static str,
    pub label_location: &'static str,
    pub label_details: &'static str,
    pub label_target: &'static str,
    /// Unit of sizes below 1 KB ("byte").
    pub bytes: &'static str,

    /// In [`crate::SystemCommand::ALL`] order.
    pub commands: [CommandText; 12],

    // Weather.
    /// "Meteo a {}".
    pub weather_in: &'static str,
    pub weather_loading: &'static str,
    pub weather_not_found: &'static str,
    /// "Nessun luogo corrisponde a «{}»."
    pub weather_no_place: &'static str,
    pub weather_unavailable: &'static str,
    /// "Probabilità di pioggia: {}%".
    pub rain_chance: &'static str,
    /// "Max: {}  Min: {}".
    pub max_min: &'static str,
    pub now: &'static str,
    pub today: &'static str,
    /// Sunday first.
    pub weekdays: [&'static str; 7],
    /// In [`Condition`] order.
    pub conditions: [&'static str; Condition::COUNT],
    pub weather_attribution: &'static str,
    /// Words that start a weather question, longest first. `true`: a place
    /// must follow, introduced by a preposition (the word alone is ambiguous).
    pub weather_prefixes: &'static [(&'static str, bool)],
    /// Words that end a weather question ("Roma meteo").
    pub weather_suffixes: &'static [&'static str],
    /// Words between the question and the place ("a", "in").
    pub weather_prepositions: &'static [&'static str],

    // Converter.
    /// "Tassi di cambio del {} · Frankfurter (BCE)".
    pub rates_note: &'static str,
    /// Words separating a quantity from its target ("in", "a").
    pub connectors: &'static [&'static str],
    /// Words after a percentage that apply it to a number ("20% di 80").
    pub percent_of: &'static [&'static str],

    /// File-type tags of the search bar.
    pub filters: FilterText,

    /// The settings view of `Lumen`.
    pub settings: SettingsText,

    /// Snippets and their views.
    pub snippets: SnippetText,

    /// Pages and settings of the Windows Settings app.
    pub system_settings: SystemSettingsText,
}

/// Text of the Windows Settings results (see [`crate::system_settings`]).
#[derive(Debug, PartialEq, Eq)]
pub struct SystemSettingsText {
    /// Section title of the results: "Impostazioni".
    pub section: &'static str,
    /// Subtitle of each result: "Impostazioni di sistema".
    pub subtitle: &'static str,
    /// Preview label of the page a setting is on.
    pub page: &'static str,
    /// Preview label of the search keywords.
    pub keywords: &'static str,
}

/// Text of the snippets (see [`crate::snippets`]).
#[derive(Debug, PartialEq, Eq)]
pub struct SnippetText {
    /// Section title of the snippets in the results.
    pub section: &'static str,
    /// The result that opens the form; "crea un…" must find it.
    pub create: CommandText,
    pub create_subtitle: &'static str,
    /// The result that opens the list of snippets.
    pub manage: CommandText,
    pub manage_subtitle: &'static str,

    // The form.
    pub edit_title: &'static str,
    pub name_label: &'static str,
    pub name_placeholder: &'static str,
    pub code_label: &'static str,
    pub code_placeholder: &'static str,
    pub editor_footer: &'static str,

    // The list.
    /// Placeholder of the search bar while the list is shown.
    pub search_placeholder: &'static str,
    pub manage_footer: &'static str,
    pub empty: &'static str,
    pub delete: &'static str,
    pub delete_again: &'static str,
    /// "Snippet «{}» eliminato".
    pub deleted: &'static str,
    pub saved: &'static str,

    // Validation.
    pub empty_name: &'static str,
    pub empty_code: &'static str,
    pub duplicate_name: &'static str,
}

/// Text of the file-type tags (see [`crate::file_filter`]).
#[derive(Debug, PartialEq, Eq)]
pub struct FilterText {
    /// Shown after the query when <kbd>Tab</kbd> would turn its last word
    /// into a tag: "Tab: solo {}".
    pub hint: &'static str,
    /// Shown after a `/` folder search: <kbd>Tab</kbd> makes the selected
    /// folder the tag, "Tab: cerca in {}".
    pub folder_hint: &'static str,
    /// Placeholder while a tag is set: "Cerca in {}…".
    pub placeholder: &'static str,
    /// Name and extra lower-case keywords of each kind, in
    /// [`crate::file_filter::FileKind::ALL`] order. The name itself is
    /// also a keyword.
    pub kinds: [CommandText; crate::file_filter::FileKind::COUNT],
}

/// Text of the settings view. The option labels name the keys of
/// `config.toml` they edit.
#[derive(Debug, PartialEq, Eq)]
pub struct SettingsText {
    /// Subtitle of the search result that opens the view.
    pub subtitle: &'static str,

    // Groups.
    pub group_general: &'static str,
    pub group_files: &'static str,
    pub group_converter: &'static str,
    pub group_weather: &'static str,
    /// The result categories ("Risultati della ricerca").
    pub group_results: &'static str,
    /// Places left out of the file results ("Esclusioni").
    pub group_exclusions: &'static str,

    // Options.
    pub language: &'static str,
    pub hotkey: &'static str,
    pub max_results_per_section: &'static str,
    pub hide_on_blur: &'static str,
    /// "Avvia con Windows".
    pub launch_at_startup: &'static str,
    pub files_enabled: &'static str,
    pub files_mode: &'static str,
    pub files_scopes: &'static str,
    pub files_exclude: &'static str,
    pub files_rescan_minutes: &'static str,
    pub files_max_results: &'static str,
    pub files_min_query_len: &'static str,
    pub files_debounce_ms: &'static str,
    pub currency_rates: &'static str,
    pub currency: &'static str,
    pub currencies: &'static str,
    pub weather_city: &'static str,
    /// Result category of files of no other category.
    pub other_files: &'static str,
    pub exclude_system_folders: &'static str,
    /// Must say that applications are still found.
    pub exclude_program_files: &'static str,
    pub exclude_dev_folders: &'static str,

    // Values.
    pub on: &'static str,
    pub off: &'static str,
    /// The `"auto"` language: the one of Windows.
    pub language_auto: &'static str,
    /// The light or dark look of the windows (option name).
    pub appearance: &'static str,
    /// The `"system"` appearance: the one of Windows apps.
    pub appearance_system: &'static str,
    pub appearance_light: &'static str,
    pub appearance_dark: &'static str,
    pub mode_auto: &'static str,
    pub mode_walk: &'static str,
    /// Empty `scopes`.
    pub all_drives: &'static str,
    /// An empty text or list.
    pub none: &'static str,

    // Footer and status.
    pub footer: &'static str,
    pub footer_editing: &'static str,
    /// Footer while the category list on the left has the keyboard.
    pub footer_categories: &'static str,
    pub saved: &'static str,
    /// "Salvataggio non riuscito: {}".
    pub save_failed: &'static str,
    pub restart_note: &'static str,
    pub restart_now: &'static str,
    /// Menu of the notification-area icon: "Apri Lumen".
    pub open_lumen: &'static str,
    /// End of the uninstaller: "Lumen è stato disinstallato."
    pub uninstalled: &'static str,
    /// "Impossibile disinstallare Lumen: {}" (the error).
    pub uninstall_failed: &'static str,
    /// "Impossibile installare Lumen: {}" (the error).
    pub install_failed: &'static str,
    pub open_file: &'static str,

    // Validation.
    pub invalid_hotkey: &'static str,
    pub hotkey_unavailable: &'static str,
    /// "Inserisci un numero da {} a {}".
    pub invalid_number: &'static str,
    /// Must mention `{query}` literally.
    /// "Codice valuta non valido: {}".
    pub invalid_currency: &'static str,
}

impl Messages {
    /// The translated name of a WMO weather code.
    pub fn condition(&self, wmo_code: u8) -> &'static str {
        self.conditions[Condition::from_wmo(wmo_code) as usize]
    }
}
