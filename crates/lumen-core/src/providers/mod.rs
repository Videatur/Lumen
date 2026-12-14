//! Synchronous result providers. Each one must answer within a few hundred
//! microseconds, because the engine runs them on every keystroke on the UI
//! thread. Slow sources (the file index) are queried separately and
//! asynchronously; see [`crate::Engine::rank_files`].

mod apps;
mod calculator;
mod clock;
mod commands;
mod dictionary;
mod direct;
mod flight;
mod notes;
mod snippets;
mod stocks;
mod system_settings;
mod timers;
mod weather;
mod wiki;

pub use apps::{AppIndex, AppsProvider};
pub use calculator::CalculatorProvider;
pub use clock::ClockProvider;
pub use commands::CommandsProvider;
pub use dictionary::DictionaryProvider;
pub use direct::DirectProvider;
pub use flight::FlightProvider;
pub use notes::NotesProvider;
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
