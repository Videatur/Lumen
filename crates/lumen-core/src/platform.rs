//! Traits implemented by an operating-system back-end.

use std::path::PathBuf;

use crate::{Action, Result};

/// An installed application as found by [`AppDiscovery`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    /// Display name, e.g. "Calcolatrice".
    pub name: String,
    /// Identifier handed back to [`ActionExecutor`] to launch the app.
    pub launch_id: String,
    /// Executable or shortcut path, when the app has one.
    pub path: Option<PathBuf>,
}

/// Enumerates installed applications (Win32 and packaged).
pub trait AppDiscovery: Send + Sync {
    /// Lists the installed applications. May be slow: callers run it on a
    /// background thread.
    fn discover(&self) -> Result<Vec<AppEntry>>;
}

/// A file or folder returned by a [`FileSearcher`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHit {
    pub path: PathBuf,
    pub is_dir: bool,
    /// Relevance computed by the searcher; higher is better.
    pub score: u32,
    /// Name shown instead of the path's last component: the localized
    /// name of a known folder ("Documenti" for `Documents`).
    pub name: Option<String>,
}

/// Searches the file system, ideally through an index. May block: callers
/// run it on a background thread.
pub trait FileSearcher: Send + Sync {
    /// Files whose name matches `query` (which may be blank when a
    /// filter is given) and that pass `filters`.
    fn search(
        &self,
        query: &str,
        filters: &crate::file_filter::Filters,
        limit: usize,
    ) -> Result<Vec<FileHit>>;

    /// Short human-readable state while the index is not ready yet or
    /// has failed (e.g. "Indicizzazione… 120 000 file"), shown in the
    /// launcher footer; `None` once searches are complete.
    fn status(&self) -> Option<String> {
        None
    }
}

/// A decoded icon: `width × height` pixels, row-major and top-down, four
/// bytes per pixel in BGRA order with straight (not premultiplied) alpha.
/// Finds files by what they contain (on Windows: the Windows Search
/// index). Slow compared with the name index: called after a pause in
/// typing, on a background thread.
pub trait ContentSearcher: Send + Sync {
    /// Up to `limit` files containing every word of `query` that pass
    /// `filters`, best first.
    fn search(
        &self,
        query: &str,
        filters: &crate::file_filter::Filters,
        limit: usize,
    ) -> Result<Vec<PathBuf>>;
}

/// A decoded icon: `width` × `height` pixels, 4 bytes each, in BGRA order.
#[derive(Clone, PartialEq, Eq)]
pub struct IconImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for IconImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "IconImage({}×{})", self.width, self.height)
    }
}

/// Loads the icon of an application or file. May block: callers run it on
/// a background thread.
pub trait IconLoader: Send + Sync {
    /// `source` is a shell parsing name as returned by
    /// [`crate::SearchItem::icon_source`]; `size` is the wanted edge in
    /// physical pixels. `Ok(None)` means the item has no icon of its own.
    fn load(&self, source: &str, size: u32) -> Result<Option<IconImage>>;

    /// The large picture of the preview panel: a thumbnail of the content
    /// where the shell has one (pictures, videos, documents), otherwise
    /// the icon. Not necessarily square; neither edge exceeds `size`.
    fn preview(&self, source: &str, size: u32) -> Result<Option<IconImage>> {
        self.load(source, size)
    }
}

/// Reads the facts shown in the preview panel. May block: callers run it
/// on a background thread.
pub trait FileInspector: Send + Sync {
    /// Reads the details of the file or folder at `path`.
    fn details(&self, path: &std::path::Path) -> Result<crate::preview::FileDetails>;
}

/// Lists the pages and settings of the system's settings app. Slow the
/// first time (seconds): callers run it on a background thread.
pub trait SettingsCatalog: Send + Sync {
    /// Reads every page and setting, from a cache when it is still valid.
    fn load(&self) -> Result<Vec<crate::system_settings::SettingEntry>>;
}

/// Carries out an [`Action`]. May block: callers run it on a background
/// thread. [`Action::CopyToClipboard`],
/// [`crate::SystemCommand::QuitLumen`] and
/// [`crate::SystemCommand::LumenSettings`] are handled by the UI.
pub trait ActionExecutor: Send + Sync {
    /// Carries out `action` (opens a file, launches an app, runs a command).
    fn execute(&self, action: &Action) -> Result<()>;
}

/// Minimal HTTPS client (used for exchange rates). May block: callers run
/// it on a background thread.
pub trait HttpClient: Send + Sync {
    /// Body of a successful (2xx) `GET`.
    fn get(&self, url: &str) -> Result<Vec<u8>>;

    /// Like [`Self::get`], with extra request headers (an API key).
    fn get_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>> {
        if headers.is_empty() {
            self.get(url)
        } else {
            Err(crate::Error::Unsupported("HTTP request headers"))
        }
    }
}
