//! The error type shared by the core and the platform back-ends.

use std::path::PathBuf;

/// Errors produced by the core and by platform back-ends.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Reading or writing a file failed.
    #[error("I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// `config.toml` is not valid TOML or has a value of the wrong type.
    #[error("invalid configuration in {path}: {source}")]
    Config {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    /// The `hotkey` option names no key or an unknown modifier.
    #[error("invalid hotkey `{0}`")]
    InvalidHotkey(String),
    /// The back-end of this operating system cannot do this.
    #[error("operation not supported on this platform: {0}")]
    Unsupported(&'static str),
    /// An operating-system call failed; the message comes from the OS.
    #[error("platform error: {0}")]
    Platform(String),
    /// An HTTP answer outside 2xx.
    #[error("HTTP {status} from {url}")]
    Http { status: u16, url: String },
    /// HTTP 429: the server asks to wait (`Retry-After`) before asking again.
    #[error("HTTP 429 (too many requests) from {url}")]
    TooManyRequests {
        url: String,
        retry_after: Option<std::time::Duration>,
    },
}

/// `Result` with [`Error`] as the default error type.
pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
