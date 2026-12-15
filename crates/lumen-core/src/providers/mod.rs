//! Synchronous result providers. Each one must answer within a few hundred
//! microseconds, because the engine runs them on every keystroke on the UI
//! thread. Slow sources (the file index) are queried separately and
//! asynchronously; see [`crate::Engine::rank_files`].

mod apps;
mod calculator;
mod clipboard;
mod clock;
mod commands;
mod dictionary;
mod direct;
mod emoji;
mod flight;
mod games;
mod gifs;
mod maps;
mod notes;
mod quicklinks;
mod snippets;
mod stocks;
mod system_settings;
mod timers;
mod weather;
mod wiki;

pub use apps::{AppIndex, AppsProvider};
pub use calculator::CalculatorProvider;
pub use clipboard::ClipboardProvider;
pub use clock::ClockProvider;
pub use commands::CommandsProvider;
pub use dictionary::DictionaryProvider;
pub use direct::DirectProvider;
pub use emoji::EmojiProvider;
pub use flight::FlightProvider;
pub use games::GamesProvider;
pub use gifs::GifsProvider;
pub use maps::MapsProvider;
pub use notes::NotesProvider;
pub use quicklinks::{
    QuicklinksProvider, link_row as quicklink_row, search_row as quicklink_search_row,
};
pub use snippets::SnippetsProvider;
pub use stocks::StockProvider;
pub use system_settings::SystemSettingsProvider;
pub use timers::TimersProvider;
pub use weather::WeatherProvider;
pub use wiki::WikiProvider;

use crate::SearchItem;
use crate::matcher::Query;

/// A source of results, queried on every keystroke.
pub trait Provider: Send + Sync {
    /// Short name used in logs.
    fn name(&self) -> &'static str;

    /// Appends matching items to `out`.
    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>);
}
