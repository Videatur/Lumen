//! The search engine: runs the providers, applies frecency and caps results.

use std::collections::HashMap;

use crate::config::Config;
use crate::convert::{Conversion, Converter, RatesStore};
use crate::dictionary::DictionaryService;
use crate::flight::{FlightCode, FlightService};
use crate::games::GameIndex;
use crate::matcher::Query;
use crate::notes::NoteStore;
use crate::platform::FileHit;
use crate::providers::{
    AppIndex, AppsProvider, CalculatorProvider, ClipboardProvider, ClockProvider, CommandsProvider,
    DictionaryProvider, DirectProvider, FlightProvider, GamesProvider, NotesProvider, Provider,
    SnippetsProvider, StockProvider, SystemSettingsProvider, TimersProvider, WeatherProvider,
    WikiProvider,
};
use crate::quicklinks::Quicklinks;
use crate::snippets::SnippetStore;
use crate::stocks::{StockQuery, StockService};
use crate::system_settings::SettingsIndex;
use crate::usage::UsageStore;
use crate::weather::WeatherService;
use crate::wiki::WikiService;
use crate::{Action, ItemKind, SearchItem};

/// Runs the synchronous providers on every query, ranks their results
/// with frecency and ranks the file hits that arrive later.
#[allow(clippy::struct_excessive_bools, reason = "one switch per category")]
pub struct Engine {
    providers: Vec<Box<dyn Provider>>,
    converter: Option<Converter>,
    weather: Option<WeatherProvider>,
    flights: bool,
    stocks: bool,
    /// Places on a map (see [`Engine::with_maps`]).
    maps: bool,
    /// GIF search (see [`Engine::with_gifs`]).
    gifs: bool,
    /// Emoji search (see [`Engine::with_emoji`]).
    emoji: bool,
    /// The games category: a keyword alone lists every game.
    games: bool,
    /// World clock, Wikipedia and dictionary result categories.
    clock: bool,
    wikipedia: bool,
    dictionary: bool,
    /// The quicklinks in use; the launcher reads them for its tag.
    quicklinks: Quicklinks,
    usage: UsageStore,
    max_per_section: usize,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field(
                "providers",
                &self.providers.iter().map(|p| p.name()).collect::<Vec<_>>(),
            )
            .field("max_per_section", &self.max_per_section)
            .finish_non_exhaustive()
    }
}

impl Engine {
    /// The standard provider set. `rates` holds the exchange rates, filled
    /// in (and refreshed) by the caller.
    /// `weather` caches forecasts, downloaded by the caller.
    /// `wiki` caches Wikipedia articles, downloaded by the caller.
    /// `dictionary` caches word definitions, downloaded by the caller.
    /// `flights` caches flight status, downloaded by the caller.
    /// `stocks` caches stock quotes, downloaded by the caller.
    /// `snippets` are the user's saved snippets, `notes` their notes.
    /// `settings` are the pages of the Windows Settings app, loaded by the caller.
    /// `games` are the installed games, found by the caller.
    #[allow(clippy::too_many_arguments, reason = "the shared stores, built once")]
    pub fn new(
        config: &Config,
        apps: AppIndex,
        usage: UsageStore,
        rates: RatesStore,
        weather: WeatherService,
        wiki: WikiService,
        dictionary: DictionaryService,
        flights: FlightService,
        stocks: StockService,
        snippets: SnippetStore,
        notes: NoteStore,
        settings: SettingsIndex,
        games: GameIndex,
    ) -> Self {
        let converter = config
            .converter
            .enabled
            .then(|| Converter::new(&config.converter, rates));
        let weather = config
            .weather
            .enabled
            .then(|| WeatherProvider::new(weather, config.weather.city.clone()));
        let results = &config.results;
        let mut providers: Vec<Box<dyn Provider>> = Vec::new();
        if converter.is_some() || results.calculator {
            providers.push(Box::new(CalculatorProvider::new(
                converter.clone(),
                results.calculator,
            )));
        }
        if results.clock {
            providers.push(Box::new(ClockProvider));
        }
        if results.wikipedia {
            providers.push(Box::new(WikiProvider::new(wiki)));
        }
        if results.dictionary {
            providers.push(Box::new(DictionaryProvider::new(dictionary)));
        }
        providers.push(Box::new(DirectProvider));
        if results.applications {
            providers.push(Box::new(AppsProvider::new(
                apps,
                results.games.then(|| games.clone()),
            )));
        }
        if results.games {
            providers.push(Box::new(GamesProvider::new(games)));
        }
        providers.push(Box::new(CommandsProvider::new(results.commands)));
        providers.push(Box::new(SnippetsProvider::new(snippets, results.snippets)));
        providers.push(Box::new(NotesProvider::new(notes, results.notes)));
        providers.push(Box::new(TimersProvider));
        providers.push(Box::new(ClipboardProvider));
        if config.system_settings.enabled {
            // Before snippets, notes and timers.
            providers.insert(
                providers.len() - 3,
                Box::new(SystemSettingsProvider::new(settings)),
            );
        }
        if config.stocks.enabled {
            providers.insert(1.min(providers.len()), Box::new(StockProvider::new(stocks)));
        }
        if config.flights.enabled {
            providers.insert(
                1.min(providers.len()),
                Box::new(FlightProvider::new(flights)),
            );
        }
        if let Some(weather) = &weather {
            providers.insert(1.min(providers.len()), Box::new(weather.clone()));
        }
        let quicklinks = Quicklinks::new(&config.quicklinks);
        if !quicklinks.is_empty() {
            providers.push(Box::new(crate::providers::QuicklinksProvider::new(
                quicklinks.clone(),
            )));
        }
        let mut engine = Self::with_providers(providers, usage, config.max_results_per_section);
        engine.quicklinks = quicklinks;
        engine.converter = converter;
        engine.weather = weather;
        engine.flights = config.flights.enabled;
        engine.stocks = config.stocks.enabled;
        engine.games = results.games;
        engine.clock = results.clock;
        engine.wikipedia = results.wikipedia;
        engine.dictionary = results.dictionary;
        engine
    }

    fn with_providers(
        providers: Vec<Box<dyn Provider>>,
        usage: UsageStore,
        max_per_section: usize,
    ) -> Self {
        Self {
            providers,
            converter: None,
            weather: None,
            flights: false,
            stocks: false,
            maps: false,
            gifs: false,
            emoji: false,
            games: false,
            clock: true,
            wikipedia: true,
            dictionary: true,
            quicklinks: Quicklinks::default(),
            usage,
            max_per_section: max_per_section.max(1),
        }
    }

    /// Adds the places row (`mappa Colosseo`), reading the cache of
    /// `service`, when the maps are on in `config`.
    #[must_use]
    pub fn with_maps(
        mut self,
        service: crate::maps::MapService,
        config: &crate::maps::MapsConfig,
    ) -> Self {
        self.maps = config.enabled;
        if config.enabled {
            let provider =
                crate::providers::MapsProvider::new(service, !config.geoapify_key.is_blank());
            let at = 1.min(self.providers.len());
            self.providers.insert(at, Box::new(provider));
        }
        self
    }

    /// Adds the GIF row (`gifs gatti`) when GIF search is on in `config`.
    #[must_use]
    pub fn with_gifs(mut self, config: &crate::gifs::GifsConfig) -> Self {
        self.gifs = config.enabled;
        if config.enabled {
            let provider = crate::providers::GifsProvider::new(!config.giphy_key.is_blank());
            let at = 1.min(self.providers.len());
            self.providers.insert(at, Box::new(provider));
        }
        self
    }

    /// Whether `gifs` + Tab opens the GIF grid.
    pub fn gifs_enabled(&self) -> bool {
        self.gifs
    }

    /// Adds the emoji row (`emoji cuore`) when emoji search is on in
    /// `config`.
    #[must_use]
    pub fn with_emoji(mut self, config: &crate::emoji::EmojiConfig) -> Self {
        self.emoji = config.enabled;
        if config.enabled {
            let at = 1.min(self.providers.len());
            self.providers
                .insert(at, Box::new(crate::providers::EmojiProvider));
        }
        self
    }

    /// Whether `emoji` + Tab opens the emoji grid.
    pub fn emoji_enabled(&self) -> bool {
        self.emoji
    }

    /// Runs every synchronous provider. Results are sorted by descending
    /// score and capped per [`ItemKind`].
    pub fn search(&mut self, raw: &str) -> Vec<SearchItem> {
        let Some(query) = Query::parse(raw) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for provider in &self.providers {
            provider.search(&query, &mut items);
        }
        if self.games && crate::games::is_list_keyword(raw) {
            // Every game, by name, as many as there are.
            let (games, rest): (Vec<_>, Vec<_>) =
                items.into_iter().partition(|i| i.kind == ItemKind::Game);
            let mut items = self.finish(rest);
            let mut games = games;
            games.sort_by_key(|item| std::cmp::Reverse(item.score));
            items.extend(games);
            items.sort_by_key(|item| std::cmp::Reverse(item.score));
            return items;
        }
        self.finish(items)
    }

    /// Turns file-index hits (already scored by the index) into ranked
    /// items, applying frecency and the per-section cap.
    pub fn rank_files(&self, hits: Vec<FileHit>) -> Vec<SearchItem> {
        let items = hits
            .into_iter()
            .map(|hit| {
                let name = hit.name.unwrap_or_else(|| {
                    hit.path.file_name().map_or_else(
                        || hit.path.display().to_string(),
                        |n| n.to_string_lossy().into_owned(),
                    )
                });
                let subtitle = hit
                    .path
                    .parent()
                    .map_or_default(|p| p.display().to_string());
                SearchItem {
                    id: format!("path:{}", hit.path.display()),
                    title: name,
                    subtitle,
                    kind: if hit.is_dir {
                        ItemKind::Folder
                    } else {
                        ItemKind::File
                    },
                    action: Action::OpenPath(hit.path.clone()),
                    secondary_action: Some(Action::RevealPath(hit.path)),
                    score: hit.score,
                }
            })
            .collect();
        self.finish(items)
    }

    /// Turns the files found by their contents (best first) into items of
    /// the "file contents" section. They rank below the name matches, so
    /// a file named like the query keeps the top hit.
    pub fn rank_contents(&self, paths: Vec<std::path::PathBuf>) -> Vec<SearchItem> {
        let items = paths
            .into_iter()
            .enumerate()
            .map(|(rank, path)| {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                SearchItem {
                    id: format!("path:{}", path.display()),
                    title: name,
                    subtitle: path.parent().map_or_default(|p| p.display().to_string()),
                    kind: ItemKind::Content,
                    action: Action::OpenPath(path.clone()),
                    secondary_action: Some(Action::RevealPath(path)),
                    score: CONTENT_SCORE.saturating_sub(u32::try_from(rank).unwrap_or(u32::MAX)),
                }
            })
            .collect();
        self.finish(items)
    }

    /// The unit or currency conversion of `raw`, with the details shown
    /// next to the results.
    pub fn conversion(&self, raw: &str) -> Option<Conversion> {
        self.converter.as_ref()?.convert(raw)
    }

    /// The places whose time `raw` asks for (`ora a Tokyo`), in the order
    /// of their rows; empty when it is not a world clock question.
    pub fn clock_answers(&self, raw: &str) -> Vec<crate::world_clock::Answer> {
        if !self.clock {
            return Vec::new();
        }
        crate::world_clock::answers(raw)
    }

    /// The place whose weather `raw` asks for, if it is a weather question.
    pub fn weather_place(&self, raw: &str) -> Option<String> {
        self.weather.as_ref()?.place(raw)
    }

    /// The flight number in `raw` (`BA251`, `volo AZ610`), if any.
    pub fn flight_code(&self, raw: &str) -> Option<FlightCode> {
        self.flights.then(|| crate::flight::parse_query(raw))?
    }

    /// The stock `raw` asks for (`AAPL`, `azioni apple`), if any.
    pub fn stock_query(&self, raw: &str) -> Option<StockQuery> {
        self.stocks.then(|| crate::stocks::parse_query(raw))?
    }

    /// The place `raw` asks for (`mappa Colosseo`), if any.
    pub fn place_query(&self, raw: &str) -> Option<crate::maps::PlaceQuery> {
        self.maps.then(|| crate::maps::parse_query(raw))?
    }

    /// The word `raw` asks the dictionary about (`definisci casa`), if any.
    pub fn dictionary_word(&self, raw: &str) -> Option<String> {
        self.dictionary
            .then(|| crate::dictionary::parse_query(raw))?
    }

    /// The topic `raw` asks Wikipedia about (`wiki Dante`), if any.
    pub fn wiki_topic(&self, raw: &str) -> Option<String> {
        self.wikipedia.then(|| crate::wiki::parse_query(raw))?
    }

    /// The quicklinks in use (none while switched off).
    pub fn quicklinks(&self) -> &Quicklinks {
        &self.quicklinks
    }

    /// Remembers that `item` was opened, so it ranks higher next time.
    pub fn record_use(&mut self, item: &SearchItem) {
        if has_frecency(item.kind) {
            self.usage.record(&item.id);
        }
    }

    /// Records the use of `id`, which is not a result (an emoji of the
    /// grid, see [`crate::emoji::Catalog::frequent`]).
    pub fn record_id(&mut self, id: &str) {
        self.usage.record(id);
    }

    /// The frecency data, to be saved on disk.
    pub fn usage(&self) -> &UsageStore {
        &self.usage
    }

    fn finish(&self, mut items: Vec<SearchItem>) -> Vec<SearchItem> {
        for item in &mut items {
            if has_frecency(item.kind) {
                item.score = item.score.saturating_add(self.usage.boost(&item.id));
            }
        }
        // Stable sort: equal scores keep provider order.
        items.sort_by_key(|item| std::cmp::Reverse(item.score));
        let mut per_kind: HashMap<ItemKind, usize> = HashMap::new();
        items.retain(|item| {
            let n = per_kind.entry(item.kind).or_default();
            *n += 1;
            *n <= self.max_per_section
        });
        items
    }
}

/// Score of the best content match: below a fair name match.
const CONTENT_SCORE: u32 = 60;

fn has_frecency(kind: ItemKind) -> bool {
    !matches!(
        kind,
        ItemKind::Calculator
            | ItemKind::Weather
            | ItemKind::Flight
            | ItemKind::Stock
            | ItemKind::Place
            | ItemKind::Gif
            | ItemKind::Emoji
            | ItemKind::Clock
            | ItemKind::Knowledge
            | ItemKind::Definition
            | ItemKind::Translation
            | ItemKind::Web
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::platform::AppEntry;

    fn engine() -> Engine {
        let apps = AppIndex::default();
        apps.replace(
            [
                "Notepad",
                "Notepad++",
                "Paint",
                "Calcolatrice",
                "Visual Studio Code",
            ]
            .iter()
            .map(|n| AppEntry {
                name: (*n).to_owned(),
                launch_id: n.to_lowercase(),
                path: None,
            })
            .collect(),
        );
        Engine::new(
            &Config::default(),
            apps,
            UsageStore::default(),
            RatesStore::default(),
            WeatherService::default(),
            WikiService::default(),
            DictionaryService::default(),
            FlightService::default(),
            StockService::default(),
            SnippetStore::default(),
            NoteStore::default(),
            SettingsIndex::default(),
            GameIndex::default(),
        )
    }

    #[test]
    fn empty_query_has_no_results() {
        assert!(engine().search("  ").is_empty());
    }

    #[test]
    fn calculator_comes_first() {
        let results = engine().search("2*21");
        assert_eq!(results[0].kind, ItemKind::Calculator);
        assert_eq!(results[0].title, "42");
    }

    #[test]
    fn conversions_replace_the_calculator() {
        let _it = crate::i18n::scoped(crate::i18n::Lang::It);
        let mut e = engine();
        let results = e.search("7km");
        assert_eq!(results[0].kind, ItemKind::Calculator);
        assert_eq!(results[0].title, "4,35 miglia");
        assert_eq!(e.conversion("7km").unwrap().others.len(), 4);
        assert_eq!(e.conversion("2*21"), None);
    }

    #[test]
    fn weather_questions() {
        let _it = crate::i18n::scoped(crate::i18n::Lang::It);
        let mut e = engine();
        let results = e.search("meteo a Bari");
        assert_eq!(results[0].kind, ItemKind::Weather);
        assert_eq!(e.weather_place("meteo a Bari").as_deref(), Some("Bari"));
        assert_eq!(e.weather_place("meteo").as_deref(), Some("Roma"));
        assert_eq!(e.weather_place("note"), None);
    }

    #[test]
    fn world_clock_questions() {
        let _it = crate::i18n::scoped(crate::i18n::Lang::It);
        let mut e = engine();
        for raw in ["ora a Tokyo", "time in Tokyo", "Tokyo time"] {
            let results = e.search(raw);
            assert_eq!(results[0].kind, ItemKind::Clock, "{raw}");
            assert!(
                results.iter().all(|r| r.kind != ItemKind::Calculator),
                "{raw}"
            );
        }
        assert_eq!(e.clock_answers("ora a Londra")[0].reading.place, "Londra");
        assert!(e.clock_answers("2 h in min").is_empty());
        assert!(
            e.search("2 h in min")
                .iter()
                .all(|r| r.kind != ItemKind::Clock)
        );
        assert!(e.clock_answers("meteo a Bari").is_empty());
        assert_eq!(e.search("8am PST")[0].kind, ItemKind::Clock);
        assert!(
            e.search("8am PST")
                .iter()
                .all(|r| r.kind != ItemKind::Calculator)
        );
    }

    #[test]
    fn no_web_search_fallback() {
        let results = engine().search("note");
        assert!(results.iter().all(|r| r.kind != ItemKind::Web));
        assert_eq!(results[0].title, "Notepad");
        assert!(engine().search("zzqqxx").is_empty());
    }

    #[test]
    fn frecency_reorders() {
        let mut e = engine();
        let first = e.search("note");
        assert_eq!(first[0].title, "Notepad");
        let plus = first
            .iter()
            .find(|i| i.title == "Notepad++")
            .unwrap()
            .clone();
        for _ in 0..5 {
            e.record_use(&plus);
        }
        assert_eq!(e.search("note")[0].title, "Notepad++");
    }

    #[test]
    fn per_section_cap() {
        let config = Config {
            max_results_per_section: 1,
            ..Config::default()
        };
        let apps = AppIndex::default();
        apps.replace(
            (0..10)
                .map(|i| AppEntry {
                    name: format!("App {i}"),
                    launch_id: i.to_string(),
                    path: None,
                })
                .collect(),
        );
        let mut e = Engine::new(
            &config,
            apps,
            UsageStore::default(),
            RatesStore::default(),
            WeatherService::default(),
            WikiService::default(),
            DictionaryService::default(),
            FlightService::default(),
            StockService::default(),
            SnippetStore::default(),
            NoteStore::default(),
            SettingsIndex::default(),
            GameIndex::default(),
        );
        let apps_found = e
            .search("app")
            .iter()
            .filter(|i| i.kind == ItemKind::Application)
            .count();
        assert_eq!(apps_found, 1);
    }

    #[test]
    fn windows_settings_can_be_switched_off() {
        let settings = SettingsIndex::default();
        settings.replace(vec![crate::system_settings::SettingEntry {
            id: "AAA_SettingsPageClipboard".into(),
            title: "Impostazioni Appunti".into(),
            keywords: Vec::new(),
            uri: "ms-settings:clipboard".into(),
            page: None,
            glyph: None,
        }]);
        let found = |config: &Config| {
            Engine::new(
                config,
                AppIndex::default(),
                UsageStore::default(),
                RatesStore::default(),
                WeatherService::default(),
                WikiService::default(),
                DictionaryService::default(),
                FlightService::default(),
                StockService::default(),
                SnippetStore::default(),
                NoteStore::default(),
                settings.clone(),
                GameIndex::default(),
            )
            .search("appunti")
            .iter()
            .filter(|i| i.kind == ItemKind::Setting)
            .count()
        };
        let mut config = Config::default();
        assert_eq!(found(&config), 1);
        config.system_settings.enabled = false;
        assert_eq!(found(&config), 0);
    }

    #[test]
    fn games_replace_their_shortcuts_and_a_keyword_lists_them_all() {
        use crate::games::Launcher;
        use crate::games::tests::game;
        let _it = crate::i18n::scoped(crate::i18n::Lang::It);
        let apps = AppIndex::default();
        apps.replace(vec![AppEntry {
            name: "Warframe".into(),
            launch_id: "steam://rungameid/230410".into(),
            path: None,
        }]);
        let games = GameIndex::default();
        games.replace(
            (0..10)
                .map(|i| game(Launcher::Steam, &i.to_string(), &format!("Game {i}")))
                .chain([game(Launcher::Steam, "230410", "Warframe")])
                .collect(),
        );
        let engine = |config: &Config| {
            Engine::new(
                config,
                apps.clone(),
                UsageStore::default(),
                RatesStore::default(),
                WeatherService::default(),
                WikiService::default(),
                DictionaryService::default(),
                FlightService::default(),
                StockService::default(),
                SnippetStore::default(),
                NoteStore::default(),
                SettingsIndex::default(),
                games.clone(),
            )
        };
        let mut config = Config::default();
        let found = engine(&config).search("warframe");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ItemKind::Game);
        // Not capped at max_results_per_section.
        let all = engine(&config).search("giochi");
        assert_eq!(all.iter().filter(|i| i.kind == ItemKind::Game).count(), 11);
        assert_eq!(all[0].title, "Game 0");
        // A name search stays capped.
        let named = engine(&config).search("game");
        assert_eq!(
            named.iter().filter(|i| i.kind == ItemKind::Game).count(),
            11
        );
        assert_eq!(
            engine(&config).search("gam").len(),
            config.max_results_per_section
        );
        config.results.games = false;
        let found = engine(&config).search("warframe");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, ItemKind::Application);
        assert!(engine(&config).search("giochi").is_empty());
    }

    #[test]
    fn result_categories_can_be_switched_off() {
        let _it = crate::i18n::scoped(crate::i18n::Lang::It);
        let mut config = Config::default();
        config.results.applications = false;
        config.results.calculator = false;
        config.results.clock = false;
        config.results.wikipedia = false;
        config.results.commands = false;
        let apps = AppIndex::default();
        apps.replace(vec![AppEntry {
            name: "Notepad".into(),
            launch_id: "notepad".into(),
            path: None,
        }]);
        let mut e = Engine::new(
            &config,
            apps,
            UsageStore::default(),
            RatesStore::default(),
            WeatherService::default(),
            WikiService::default(),
            DictionaryService::default(),
            FlightService::default(),
            StockService::default(),
            SnippetStore::default(),
            NoteStore::default(),
            SettingsIndex::default(),
            GameIndex::default(),
        );
        // Only "Create a note" and "Open notes", which are always found.
        assert!(
            e.search("note")
                .iter()
                .all(|i| matches!(i.action, Action::Notes(_)))
        );
        assert!(e.search("2*21").is_empty());
        // Conversions have their own switch, still on.
        assert_eq!(e.search("7km")[0].kind, ItemKind::Calculator);
        assert!(e.search("ora a Tokyo").is_empty());
        assert!(e.clock_answers("ora a Tokyo").is_empty());
        assert_eq!(e.wiki_topic("wiki Dante"), None);
        assert!(e.search("blocca").is_empty());
        // The settings can always be opened.
        assert!(
            e.search("impostazioni lumen")
                .iter()
                .any(|i| i.action == Action::System(crate::SystemCommand::LumenSettings))
        );
    }

    #[test]
    fn files_keep_index_order_and_kind() {
        let e = engine();
        let hits = vec![
            FileHit {
                path: PathBuf::from("/docs/minutes.txt"),
                is_dir: false,
                score: 10,
                name: None,
            },
            FileHit {
                path: PathBuf::from("/docs/reports"),
                is_dir: true,
                score: 500,
                name: Some("Rapporti".into()),
            },
        ];
        let items = e.rank_files(hits);
        assert_eq!(items[0].title, "Rapporti");
        assert_eq!(items[0].kind, ItemKind::Folder);
        assert_eq!(items[1].subtitle, "/docs");
    }
}
