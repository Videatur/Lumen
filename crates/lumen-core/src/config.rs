//! User configuration, stored as TOML in `%APPDATA%\Lumen\config.toml`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::hotkey::Hotkey;
use crate::i18n::Lang;
use crate::secret::Secret;

const APP_DIR: &str = "Lumen";
/// Name of the data folders before the app was renamed to Lumen.
const LEGACY_APP_DIR: &str = "RustLight";

/// The whole user configuration; every field has a default, so a partial
/// (or missing) file is valid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Interface language: `"auto"` follows the Windows display language,
    /// otherwise an ISO 639-1 code of an EU language (`"it"`, `"de"`, ...).
    pub language: String,
    /// Light or dark windows: `"system"` follows the Windows app theme.
    pub appearance: Appearance,
    /// Global shortcut that toggles the launcher, e.g. `"alt+space"`.
    pub hotkey: String,
    /// Maximum results per section.
    pub max_results_per_section: usize,
    /// Hide the launcher when it loses focus.
    pub hide_on_blur: bool,
    /// Start Lumen (without showing it) when the user signs in to Windows.
    pub launch_at_startup: bool,
    pub file_search: FileSearchConfig,
    pub converter: ConverterConfig,
    pub weather: WeatherConfig,
    pub flights: FlightsConfig,
    pub stocks: StocksConfig,
    pub system_settings: SystemSettingsConfig,
    pub results: ResultsConfig,
    pub notes: NotesConfig,
    pub timers: TimersConfig,
    pub clipboard: ClipboardConfig,
    /// Keywords that open or search web sites (see [`crate::quicklinks`]).
    pub quicklinks: crate::quicklinks::QuicklinksConfig,
    pub translate: crate::translate::TranslateConfig,
    /// Places on a map (see [`crate::maps`]).
    pub maps: crate::maps::MapsConfig,
    /// GIF search on GIPHY (see [`crate::gifs`]).
    pub gifs: crate::gifs::GifsConfig,
    /// Emoji search (see [`crate::emoji`]).
    pub emoji: crate::emoji::EmojiConfig,
}

/// The timers window (see [`crate::timers`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TimersConfig {
    /// Global shortcut that shows or hides the timers window, e.g.
    /// `"alt+t"`; empty for none.
    pub hotkey: String,
    /// The window floats above the other windows.
    pub always_on_top: bool,
    /// The sound of alarms and ended timers: `"default"` (the Windows
    /// sound scheme's alarm) or a sound of `C:\Windows\Media`, such as
    /// `"Alarm03"` (see [`crate::timers::SOUNDS`]).
    pub sound: String,
}

impl Default for TimersConfig {
    fn default() -> Self {
        Self {
            hotkey: String::new(),
            always_on_top: true,
            sound: "default".to_owned(),
        }
    }
}

impl TimersConfig {
    /// The shortcut, if one is set.
    pub fn parsed_hotkey(&self) -> Option<Result<Hotkey>> {
        let text = self.hotkey.trim();
        (!text.is_empty()).then(|| text.parse())
    }
}

/// The clipboard history (see [`crate::clipboard`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClipboardConfig {
    /// Record the text and links copied. Off by default, like Spotlight:
    /// switching it off forgets every entry.
    pub enabled: bool,
    /// How long entries are kept: `"30m"`, `"8h"`, `"7d"` or `"30d"`.
    pub retention: crate::clipboard::Retention,
    /// Global shortcut that shows the history in the launcher, e.g.
    /// `"alt+shift+v"`; empty for none.
    pub hotkey: String,
    /// Programs whose copies are never recorded, by executable name
    /// (`"KeePassXC"` or `"keepassxc.exe"`). Password managers that mark
    /// their copies as private are left out anyway.
    pub ignore_apps: Vec<String>,
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            retention: crate::clipboard::Retention::default(),
            hotkey: "alt+shift+v".to_owned(),
            ignore_apps: [
                "KeePass",
                "KeePassXC",
                "1Password",
                "Bitwarden",
                "Dashlane",
                "NordPass",
                "Enpass",
                "LastPass",
                "RoboForm",
                "ProtonPass",
            ]
            .map(str::to_owned)
            .to_vec(),
        }
    }
}

impl ClipboardConfig {
    /// The shortcut, if one is set.
    pub fn parsed_hotkey(&self) -> Option<Result<Hotkey>> {
        let text = self.hotkey.trim();
        (!text.is_empty()).then(|| text.parse())
    }
}

/// The notes window (see [`crate::notes`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NotesConfig {
    /// Global shortcut that opens a new note (or hides the notes window
    /// when it is in front), e.g. `"alt+n"`; empty for none.
    pub hotkey: String,
    /// The window floats above the other windows.
    pub always_on_top: bool,
    /// The shortcut starts the new note with the text selected in the
    /// program in front, and opens the window beside the mouse pointer.
    pub selected_text: bool,
}

impl Default for NotesConfig {
    fn default() -> Self {
        Self {
            hotkey: "alt+n".to_owned(),
            always_on_top: true,
            selected_text: true,
        }
    }
}

impl NotesConfig {
    /// The shortcut, if one is set.
    pub fn parsed_hotkey(&self) -> Option<Result<Hotkey>> {
        let text = self.hotkey.trim();
        (!text.is_empty()).then(|| text.parse())
    }
}

/// Which kinds of results the launcher shows, like the "Search results"
/// list of Spotlight. Each is on by default. Conversions, weather,
/// flights, Windows Settings pages and file contents have their own
/// `enabled` (or `contents`) key in their table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[allow(clippy::struct_excessive_bools, reason = "one switch per category")]
pub struct ResultsConfig {
    pub applications: bool,
    /// Installed games (Steam, Epic Games, GOG, Ubisoft Connect, EA app,
    /// Battle.net, Riot, Rockstar Games, Xbox). Their shortcuts leave the
    /// applications.
    pub games: bool,
    /// Arithmetic (`2+2`); conversions are `converter.enabled`.
    pub calculator: bool,
    /// World clock (`ora a Tokyo`).
    pub clock: bool,
    pub wikipedia: bool,
    /// Word definitions (`definisci casa`), from Wiktionary.
    pub dictionary: bool,
    /// System commands (lock, shut down, ...). `Lumen`'s own entries
    /// (its settings, quit) are always found.
    pub commands: bool,
    /// Saved snippets ("Create a snippet" is always found).
    pub snippets: bool,
    /// Saved notes ("Create a note" is always found).
    pub notes: bool,
    pub folders: bool,
    /// Documents other than PDF (Word, Excel, text, ...).
    pub documents: bool,
    pub pdf: bool,
    pub images: bool,
    pub videos: bool,
    pub music: bool,
    pub archives: bool,
    /// Files of any other type (programs, code, ...).
    pub other_files: bool,
}

impl Default for ResultsConfig {
    fn default() -> Self {
        Self {
            applications: true,
            games: true,
            calculator: true,
            clock: true,
            wikipedia: true,
            dictionary: true,
            commands: true,
            snippets: true,
            notes: true,
            folders: true,
            documents: true,
            pdf: true,
            images: true,
            videos: true,
            music: true,
            archives: true,
            other_files: true,
        }
    }
}

/// Pages and settings of the Windows Settings app in the results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SystemSettingsConfig {
    pub enabled: bool,
}

impl Default for SystemSettingsConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Flight status (`BA251`, `volo AZ610`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FlightsConfig {
    pub enabled: bool,
    /// Optional `AeroDataBox` key: asked first for status, terminals,
    /// gates and times. Empty: not used. Encrypted in the file (see
    /// [`crate::secret`]).
    pub aerodatabox_key: Secret,
    /// Where the key comes from.
    pub aerodatabox_service: AeroDataBoxService,
    /// Read status, airports, times, gates and track from the public
    /// `FlightStats` pages (on by default; personal use only: their terms
    /// do not allow automated access). Off: only the live position from
    /// `adsb.fi`, or `AeroDataBox` with a key.
    pub flightstats: bool,
}

impl Default for FlightsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            aerodatabox_key: Secret::default(),
            aerodatabox_service: AeroDataBoxService::ApiMarket,
            flightstats: true,
        }
    }
}

/// Stock quotes (`AAPL`, `azioni apple`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StocksConfig {
    pub enabled: bool,
    /// Optional free Finnhub key, for the P/E of US stocks. Empty: the
    /// P/E is not shown. Encrypted in the file (see [`crate::secret`]).
    pub finnhub_key: Secret,
}

impl Default for StocksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            finnhub_key: Secret::default(),
        }
    }
}

/// The marketplace an `AeroDataBox` key was issued by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AeroDataBoxService {
    /// `api.market`.
    #[default]
    #[serde(rename = "api.market")]
    ApiMarket,
    #[serde(rename = "rapidapi")]
    RapidApi,
}

/// Weather forecasts (`meteo Roma`), from Open-Meteo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeatherConfig {
    pub enabled: bool,
    /// Place shown for a bare `meteo` / `weather`; empty disables it.
    pub city: String,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            city: "Roma".to_owned(),
        }
    }
}

/// Unit and currency conversion (`7km`, `7 usd`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConverterConfig {
    pub enabled: bool,
    /// Download exchange rates (Frankfurter API, cached for offline use).
    pub currency_rates: bool,
    /// Currency an amount converts to when no target is typed (ISO code).
    pub currency: String,
    /// Currencies listed in the detail panel, in order (ISO codes). The
    /// first one other than `currency` is the target for amounts already
    /// in `currency`.
    pub currencies: Vec<String>,
}

impl Default for ConverterConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            currency_rates: true,
            currency: "EUR".to_owned(),
            currencies: ["USD", "EUR", "GBP", "CHF", "JPY", "CAD"]
                .map(str::to_owned)
                .to_vec(),
        }
    }
}

/// The look of Lumen's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Light or dark like Windows apps (Settings › Personalization ›
    /// Colors › "Choose your default app mode").
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    /// In the order the settings view cycles them.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// Whether the windows are light, given whether Windows apps are.
    pub const fn is_light(self, system_light: bool) -> bool {
        match self {
            Self::System => system_light,
            Self::Light => true,
            Self::Dark => false,
        }
    }
}

/// How the file index is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IndexMode {
    /// Read the NTFS master file table and follow the USN journal (real
    /// time, all files on all NTFS drives). The volumes are read by the
    /// `Lumen Index` service; without it, by an elevated helper (one UAC
    /// prompt). Falls back to `walk` if elevation is refused.
    #[default]
    Auto,
    /// Never elevate: walk the folders in `scopes` and rescan periodically.
    Walk,
}

/// File search: the name index (`mode`) and its filters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[allow(clippy::struct_excessive_bools, reason = "independent switches")]
pub struct FileSearchConfig {
    pub enabled: bool,
    pub mode: IndexMode,
    /// Folders to walk in `walk` mode (or after a refused elevation).
    /// Empty means every fixed drive.
    pub scopes: Vec<PathBuf>,
    /// Results whose path contains one of these fragments (any case) are hidden.
    pub exclude: Vec<String>,
    /// Full rescan period in `walk` mode.
    pub rescan_minutes: u64,
    pub max_results: usize,
    /// Minimum query length before the file index is queried.
    pub min_query_len: usize,
    /// Debounce between the last keystroke and the index query.
    pub debounce_ms: u64,
    /// Also search inside files, through the Windows Search index.
    pub contents: bool,
    /// Hide what is in `Windows`, `ProgramData` and every `AppData`.
    pub exclude_system_folders: bool,
    /// Hide the files and folders of `Program Files` (installed apps are
    /// still found as applications).
    pub exclude_program_files: bool,
    /// Hide `node_modules`, `.git`, `target` and other tool folders.
    pub exclude_dev_folders: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: "auto".to_owned(),
            appearance: Appearance::System,
            hotkey: "alt+space".to_owned(),
            max_results_per_section: 6,
            hide_on_blur: true,
            launch_at_startup: true,
            file_search: FileSearchConfig::default(),
            converter: ConverterConfig::default(),
            weather: WeatherConfig::default(),
            flights: FlightsConfig::default(),
            stocks: StocksConfig::default(),
            system_settings: SystemSettingsConfig::default(),
            results: ResultsConfig::default(),
            notes: NotesConfig::default(),
            timers: TimersConfig::default(),
            clipboard: ClipboardConfig::default(),
            quicklinks: crate::quicklinks::QuicklinksConfig::default(),
            translate: crate::translate::TranslateConfig::default(),
            maps: crate::maps::MapsConfig::default(),
            gifs: crate::gifs::GifsConfig::default(),
            emoji: crate::emoji::EmojiConfig::default(),
        }
    }
}

impl Default for FileSearchConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: IndexMode::Auto,
            scopes: Vec::new(),
            exclude: [
                r"\$recycle.bin\",
                r"\system volume information\",
                r"\windows\winsxs\",
                r"\windows\servicing\",
                r"\appdata\local\temp\",
            ]
            .map(str::to_owned)
            .to_vec(),
            rescan_minutes: 10,
            max_results: 12,
            min_query_len: 2,
            debounce_ms: 30,
            contents: true,
            exclude_system_folders: false,
            exclude_program_files: false,
            exclude_dev_folders: false,
        }
    }
}

impl Config {
    /// Renames the data folders of the old name (`%APPDATA%\RustLight`,
    /// `%LOCALAPPDATA%\RustLight`) to `Lumen`, when only the old ones exist.
    /// Call it once at startup, before anything else reads or writes them.
    pub fn migrate_legacy_dirs() {
        for base in [dirs::config_dir(), dirs::data_local_dir()]
            .into_iter()
            .flatten()
        {
            let (old, new) = (base.join(LEGACY_APP_DIR), base.join(APP_DIR));
            if old.is_dir()
                && !new.exists()
                && let Err(err) = std::fs::rename(&old, &new)
            {
                log::warn!("cannot move {} to {}: {err}", old.display(), new.display());
            }
        }
    }

    /// `%APPDATA%\Lumen\config.toml` on Windows.
    pub fn default_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join(APP_DIR).join("config.toml"))
    }

    /// `%APPDATA%\Lumen\snippets.json` on Windows: the user's
    /// snippets, next to `config.toml`.
    pub fn snippets_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join(APP_DIR).join("snippets.json"))
    }

    /// `%APPDATA%\Lumen\notes` on Windows: one Markdown file per note
    /// and `notes.json` (see [`crate::notes`]).
    pub fn notes_dir() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join(APP_DIR).join("notes"))
    }

    /// `%LOCALAPPDATA%\Lumen\clipboard` on Windows: the clipboard
    /// history, encrypted for the user (see [`crate::clipboard`]).
    pub fn clipboard_dir() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join(APP_DIR).join("clipboard"))
    }

    /// `%LOCALAPPDATA%\Lumen\notes-window.json` on Windows: where the
    /// notes window was and how big.
    pub fn notes_window_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join(APP_DIR).join("notes-window.json"))
    }

    /// `%APPDATA%\Lumen\timers.json` on Windows: the running timers,
    /// the stopwatch and the alarms (see [`crate::timers`]).
    pub fn timers_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join(APP_DIR).join("timers.json"))
    }

    /// `%LOCALAPPDATA%\Lumen\timers-window.json` on Windows: where the
    /// timers window was and how big.
    pub fn timers_window_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join(APP_DIR).join("timers-window.json"))
    }

    /// `%LOCALAPPDATA%\Lumen\usage.json` on Windows.
    pub fn usage_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join(APP_DIR).join("usage.json"))
    }

    /// `%LOCALAPPDATA%\Lumen\rates.json` on Windows: cached exchange rates.
    pub fn rates_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join(APP_DIR).join("rates.json"))
    }

    /// `%LOCALAPPDATA%\Lumen\settings_index.json` on Windows: the
    /// resolved index of the Windows Settings app (see
    /// [`crate::system_settings::SettingsCache`]).
    pub fn settings_index_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join(APP_DIR).join("settings_index.json"))
    }

    /// `%LOCALAPPDATA%\Lumen\window.json` on Windows: where the launcher
    /// window was dragged to (see [`crate::window_position`]).
    pub fn window_path() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join(APP_DIR).join("window.json"))
    }

    /// `%LOCALAPPDATA%\Lumen\logs` on Windows.
    pub fn log_dir() -> Option<PathBuf> {
        dirs::data_local_dir().map(|d| d.join(APP_DIR).join("logs"))
    }

    /// Loads the configuration, writing the defaults on first run so the
    /// user has a file to edit. API keys found in clear (typed into the
    /// file, or saved by an older version) are written back encrypted.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let config = Self::parse(&text).map_err(|source| Error::Config {
                    path: path.to_owned(),
                    source,
                })?;
                if config.secrets().any(Secret::needs_sealing) {
                    match config.save(path) {
                        Ok(()) => log::info!("API keys in {} encrypted", path.display()),
                        Err(err) => log::warn!("cannot encrypt the API keys: {err}"),
                    }
                }
                Ok(config)
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let config = Self::default();
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
                }
                let text = toml::to_string_pretty(&config).expect("config always serializes");
                std::fs::write(path, text).map_err(|e| Error::io(path, e))?;
                Ok(config)
            }
            Err(err) => Err(Error::io(path, err)),
        }
    }

    /// Writes the configuration to `path`, keeping the comments and the
    /// layout of the file already there: only the values that changed are
    /// rewritten. A file that cannot be kept (not TOML, or not a valid
    /// configuration once updated) is moved aside to `config.toml.bak`.
    /// The new file replaces the old one atomically.
    pub fn save(&self, path: &Path) -> Result<()> {
        let fresh = toml::to_string_pretty(self).expect("config always serializes");
        let text = match std::fs::read_to_string(path) {
            Ok(old) => {
                let merged = merge_toml(&old, &fresh)
                    .filter(|text| Self::parse(text).ok().as_ref() == Some(self));
                if let Some(merged) = merged {
                    merged
                } else {
                    let backup = path.with_extension("toml.bak");
                    log::warn!(
                        "{} cannot be updated in place; old file kept as {}",
                        path.display(),
                        backup.display()
                    );
                    std::fs::write(&backup, old).map_err(|e| Error::io(&backup, e))?;
                    fresh
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => fresh,
            Err(err) => return Err(Error::io(path, err)),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let temporary = path.with_extension("toml.tmp");
        std::fs::write(&temporary, text).map_err(|e| Error::io(&temporary, e))?;
        std::fs::rename(&temporary, path).map_err(|e| Error::io(path, e))
    }

    /// Parses `config.toml`, ignoring the [`REMOVED_KEYS`] of older versions.
    fn parse(text: &str) -> std::result::Result<Self, toml::de::Error> {
        let mut table: toml::Table = toml::from_str(text)?;
        for key in REMOVED_KEYS {
            table.remove(*key);
        }
        toml::Value::Table(table).try_into()
    }

    /// The API keys, stored encrypted.
    fn secrets(&self) -> impl Iterator<Item = &Secret> {
        [
            &self.flights.aerodatabox_key,
            &self.stocks.finnhub_key,
            &self.translate.azure_key,
            &self.maps.geoapify_key,
            &self.gifs.giphy_key,
        ]
        .into_iter()
    }

    /// The language forced by `language`, if it is not `"auto"`.
    pub fn language_override(&self) -> Option<Lang> {
        let tag = self.language.trim();
        if tag.is_empty() || tag.eq_ignore_ascii_case("auto") {
            return None;
        }
        let lang = Lang::from_tag(tag);
        if lang.is_none() {
            log::warn!("unsupported language {tag:?} in the configuration; using the system one");
        }
        lang
    }

    /// The launcher's global shortcut, parsed.
    pub fn parsed_hotkey(&self) -> Result<Hotkey> {
        self.hotkey.parse()
    }
}

/// Options of older versions that no longer exist (the web search engine:
/// searches are local only). Ignored when read, dropped when saved.
const REMOVED_KEYS: &[&str] = &["web_search_url"];

/// `old` with the values of `fresh` (both TOML), keeping the comments,
/// order and formatting of `old` wherever a value did not change.
fn merge_toml(old: &str, fresh: &str) -> Option<String> {
    let mut document: toml_edit::DocumentMut = old.parse().ok()?;
    let fresh: toml_edit::DocumentMut = fresh.parse().ok()?;
    for key in REMOVED_KEYS {
        document.remove(key);
    }
    merge_table(document.as_table_mut(), fresh.as_table());
    Some(document.to_string())
}

fn merge_table(target: &mut toml_edit::Table, source: &toml_edit::Table) {
    use toml_edit::Item;
    for (key, item) in source {
        match (target.get_mut(key), item) {
            (Some(Item::Table(target)), Item::Table(source)) => merge_table(target, source),
            (Some(Item::Value(old)), Item::Value(new)) => {
                if same_value(old, new) {
                    continue;
                }
                let decor = old.decor().clone();
                *old = new.clone();
                *old.decor_mut() = decor;
            }
            _ => {
                target.insert(key, item.clone());
            }
        }
    }
}

/// Equal as data, however they are written (`[1, 2]` and a multi-line array).
fn same_value(a: &toml_edit::Value, b: &toml_edit::Value) -> bool {
    fn data(value: &toml_edit::Value) -> Option<toml::Value> {
        let mut value = value.clone();
        value.decor_mut().clear();
        toml::from_str::<toml::Table>(&format!("v = {value}"))
            .ok()?
            .remove("v")
    }
    data(a).is_some_and(|a| Some(a) == data(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let text = toml::to_string_pretty(&Config::default()).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back, Config::default());
        assert!(back.parsed_hotkey().is_ok());
    }

    #[test]
    fn partial_file_uses_defaults() {
        let c: Config = toml::from_str("hotkey = \"ctrl+space\"").unwrap();
        assert_eq!(c.hotkey, "ctrl+space");
        assert!(c.file_search.enabled);
    }

    #[test]
    fn language() {
        assert_eq!(Config::default().language_override(), None);
        let c: Config = toml::from_str("language = \"de\"").unwrap();
        assert_eq!(c.language_override(), Some(Lang::De));
        let c: Config = toml::from_str("language = \"xx\"").unwrap();
        assert_eq!(c.language_override(), None);
    }

    fn temporary_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lumen-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn windows_settings_are_on_by_default() {
        assert!(Config::default().system_settings.enabled);
        let off = Config::parse("[system_settings]\nenabled = false\n").unwrap();
        assert!(!off.system_settings.enabled);
        assert_eq!(off.weather, WeatherConfig::default());
    }

    #[test]
    fn every_result_category_is_on_by_default() {
        let config = Config::parse("[results]\npdf = false\n").unwrap();
        assert!(!config.results.pdf);
        assert_eq!(
            ResultsConfig {
                pdf: true,
                ..config.results
            },
            ResultsConfig::default()
        );
        assert!(!config.file_search.exclude_program_files);
    }

    #[test]
    fn save_keeps_comments_and_untouched_values() {
        let path = temporary_file("comments.toml");
        let original = "# my settings\nlanguage = \"it\"   # forced\n\n[file_search]\nexclude = [\n    '\\tmp\\',\n]\n\n[weather]\ncity = \"Roma\" # home\n";
        std::fs::write(&path, original).unwrap();
        let mut config = Config::load_or_create(&path).unwrap();
        config.weather.city = "Milano".to_owned();
        config.save(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(
            saved.starts_with("# my settings\nlanguage = \"it\"   # forced\n"),
            "{saved}"
        );
        assert!(saved.contains("city = \"Milano\" # home"), "{saved}");
        assert!(saved.contains("exclude = [\n    '\\tmp\\',\n]"), "{saved}");
        assert_eq!(Config::load_or_create(&path).unwrap(), config);
        let _ = std::fs::remove_file(&path);
    }

    /// An older file without some keys gets them, and keeps its own lines.
    #[test]
    fn save_adds_missing_keys() {
        let path = temporary_file("partial.toml");
        let original =
            "hotkey = \"alt+space\"\n\n[file_search]\nenabled = true\ndebounce_ms = 120\n";
        std::fs::write(&path, original).unwrap();
        let mut config = Config::load_or_create(&path).unwrap();
        config.language = "en".to_owned();
        config.weather.city = "Milano".to_owned();
        config.save(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("debounce_ms = 120"), "{saved}");
        assert!(!path.with_extension("toml.bak").exists(), "{saved}");
        assert_eq!(Config::load_or_create(&path).unwrap(), config);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_replaces_a_broken_file_and_keeps_a_backup() {
        let path = temporary_file("broken.toml");
        std::fs::write(&path, "hotkye = 'x'\n").unwrap();
        let config = Config {
            hide_on_blur: false,
            ..Config::default()
        };
        config.save(&path).unwrap();
        assert_eq!(Config::load_or_create(&path).unwrap(), config);
        let backup = path.with_extension("toml.bak");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "hotkye = 'x'\n");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&backup);
    }

    /// The web search engine of older versions is ignored, then dropped.
    #[test]
    fn removed_web_search_url_is_dropped() {
        let path = temporary_file("legacy.toml");
        let original = "hotkey = \"alt+space\"\nweb_search_url = \"https://x/?q={query}\"\n";
        std::fs::write(&path, original).unwrap();
        let mut config = Config::load_or_create(&path).unwrap();
        config.hide_on_blur = false;
        config.save(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(!saved.contains("web_search_url"), "{saved}");
        assert!(!path.with_extension("toml.bak").exists(), "{saved}");
        assert_eq!(Config::load_or_create(&path).unwrap(), config);
        let _ = std::fs::remove_file(&path);
    }

    /// Keys typed in clear are encrypted when the file is loaded; comments
    /// stay, the keys are read back and never appear in `Debug`.
    #[test]
    fn plain_api_keys_are_encrypted_on_load() {
        crate::secret::scoped_protector(Some(Box::new(crate::secret::tests::Reverse)));
        let path = temporary_file("keys.toml");
        let original = "# keys\n[stocks]\nfinnhub_key = \"fh-123\" # mine\n\n[translate]\nazure_key = \"az-456\"\n";
        std::fs::write(&path, original).unwrap();
        let config = Config::load_or_create(&path).unwrap();
        assert_eq!(config.stocks.finnhub_key.expose(), "fh-123");
        assert_eq!(config.translate.azure_key.expose(), "az-456");
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(
            !saved.contains("fh-123") && !saved.contains("az-456"),
            "{saved}"
        );
        assert!(saved.contains("# keys\n[stocks]\n"), "{saved}");
        assert!(saved.contains("finnhub_key = \"dpapi:"), "{saved}");
        assert!(saved.contains(" # mine"), "{saved}");
        assert!(saved.contains("aerodatabox_key = \"\""), "{saved}");
        let again = Config::load_or_create(&path).unwrap();
        assert_eq!(again, config);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
        let shown = format!("{again:?}");
        assert!(
            !shown.contains("fh-123") && !shown.contains("az-456"),
            "{shown}"
        );
        crate::secret::scoped_protector(None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(toml::from_str::<Config>("hotkye = \"x\"").is_err());
    }
}
