//! Traits implemented by an operating-system back-end.

use std::path::PathBuf;

use crate::{Action, Result};

/// Encrypts data at rest for the signed-in user (the clipboard history,
/// the API keys of `config.toml`).
pub trait DataProtector: Send + Sync {
    fn protect(&self, data: &[u8]) -> Result<Vec<u8>>;
    fn unprotect(&self, data: &[u8]) -> Result<Vec<u8>>;
}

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

/// Finds the games installed by the game launchers. Slow (it reads the
/// launchers' records): callers run it on a background thread.
pub trait GameCatalog: Send + Sync {
    /// Every installed game. A launcher that cannot be read is skipped.
    fn discover(&self) -> Result<Vec<crate::games::GameEntry>>;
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

    /// Body of a successful (2xx) `POST` of `body`, with request headers
    /// (`Content-Type` among them).
    fn post(&self, _url: &str, _headers: &[(&str, &str)], _body: &[u8]) -> Result<Vec<u8>> {
        Err(crate::Error::Unsupported("HTTP POST"))
    }

    /// Opens a connection to the host of `url` ahead of a request, where
    /// connections are reused. Blocks: call it on a background thread.
    fn warm_up(&self, _url: &str, _headers: &[(&str, &str)]) {}
}

/// A connection opened ahead of a request is kept alive by most servers
/// for about a minute: open one to the same host at most this often.
const WARM_UP_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// Opens a connection to the host of `url` (see [`HttpClient::warm_up`])
/// while the user is still typing, so that the request that follows does
/// not wait for the TLS handshake (400–700 ms). At most once every
/// `WARM_UP_EVERY` (30 s) per host. Blocks: call it on a background thread.
pub fn warm_up(http: &dyn HttpClient, url: &str, headers: &[(&str, &str)]) {
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};
    use std::time::Instant;

    static LAST: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
    let host = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    {
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        let last = last.get_or_insert_with(HashMap::new);
        if last
            .get(&host)
            .is_some_and(|at| at.elapsed() < WARM_UP_EVERY)
        {
            return;
        }
        last.insert(host, Instant::now());
    }
    http.warm_up(url, headers);
}

#[cfg(test)]
mod warm_up_tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Recorder(Mutex<Vec<String>>);

    impl HttpClient for Recorder {
        fn get(&self, _url: &str) -> Result<Vec<u8>> {
            Ok(Vec::new())
        }

        fn warm_up(&self, url: &str, _headers: &[(&str, &str)]) {
            self.0.lock().unwrap().push(url.to_owned());
        }
    }

    #[test]
    fn once_per_host() {
        let http = Recorder::default();
        warm_up(&http, "https://a.warm.test/w/api.php", &[]);
        warm_up(&http, "https://a.warm.test/other", &[]);
        warm_up(&http, "https://b.warm.test/", &[]);
        assert_eq!(
            *http.0.lock().unwrap(),
            ["https://a.warm.test/w/api.php", "https://b.warm.test/"]
        );
    }
}
