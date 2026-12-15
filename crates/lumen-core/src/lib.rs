//! Platform-independent core of `Lumen`.
//!
//! This crate contains everything that can be unit-tested without Windows:
//! the result model ([`SearchItem`], [`Action`]), the fuzzy matcher, the
//! search [`Engine`] with its synchronous providers (applications, calculator,
//! system commands, direct URL/path), frecency ranking and the
//! user configuration, and the translations of all user-visible text
//! ([`i18n`]).
//!
//! Operating-system integration (application discovery, the file index,
//! launching, the global hotkey) is expressed through the traits in
//! [`platform`] and implemented by the `lumen-windows` crate.

pub mod clipboard;
pub mod color;
pub mod config;
pub mod content_search;
pub mod convert;
pub mod days;
pub mod dictionary;
pub mod emoji;
pub mod engine;
pub mod error;
pub mod file_date;
pub mod file_filter;
pub mod file_index;
pub mod flight;
pub mod games;
pub mod gifs;
pub mod hotkey;
pub mod i18n;
pub mod item;
pub mod keywords;
pub mod maps;
pub mod matcher;
pub mod notes;
pub mod platform;
pub mod preview;
pub mod providers;
pub mod quicklinks;
pub mod secret;
pub mod sections;
pub mod settings;
pub mod snippets;
pub mod stocks;
pub mod system_settings;
pub mod timers;
pub mod translate;
pub mod usage;
pub mod util;
pub mod weather;
pub mod wiki;
pub mod window_position;
pub mod world_clock;

pub use config::Config;
pub use engine::Engine;
pub use error::{Error, Result};
pub use item::{
    Action, ClipboardCommand, ItemKind, NoteCommand, SearchItem, SnippetCommand, SystemCommand,
    TimerCommand,
};
