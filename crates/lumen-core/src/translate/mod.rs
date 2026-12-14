//! Text translation: `traduci in inglese` + <kbd>Tab</kbd> makes a tag,
//! and the text typed after it is translated (like a translator panel in
//! Raycast).
//!
//! The command is parsed in the active language and in English (see
//! [`parse_command`]). Translations come from Microsoft Azure AI
//! Translator with the user's own key (`[translate] azure_key`, free tier
//! 2 million characters a month), otherwise from `MyMemory` without a key
//! (a few thousand characters a day). With a key the text goes to
//! Microsoft only: when Azure fails it is not sent to `MyMemory` instead.
//!
//! Only text typed after the tag is sent: nothing else typed in the
//! launcher leaves the machine. Requests are made by the UI on a
//! background thread through [`TranslateService::fetch`].

mod azure;
mod languages;
mod mymemory;
mod query;
mod text;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use query::{Command, parse_command};
pub use text::{TranslateText, of, text};

use crate::error::{Error, Result};
use crate::i18n::{self, Lang};
use crate::platform::HttpClient;
use crate::secret::Secret;

/// After a failed translation, wait this long before asking again.
const RETRY_AFTER: Duration = Duration::from_secs(10);
const MAX_CACHED: usize = 64;
/// Longer texts are cut: Azure takes 50 000 characters a request, but
/// the launcher is for sentences, and `MyMemory` counts every character.
pub const MAX_CHARS: usize = 5_000;

/// The `[translate]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TranslateConfig {
    /// Translation commands are recognized.
    pub enabled: bool,
    /// Key of an Azure AI Translator resource (free tier F0); empty for
    /// `MyMemory` only. Encrypted in the file (see [`crate::secret`]).
    pub azure_key: Secret,
    /// Region of the resource (`westeurope`); empty for a global one.
    pub azure_region: String,
    /// Optional e-mail sent to `MyMemory`, which raises its daily limit.
    pub mymemory_email: String,
}

impl Default for TranslateConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            azure_key: Secret::default(),
            azure_region: String::new(),
            mymemory_email: String::new(),
        }
    }
}

/// A language that text can be translated from or into.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Language {
    /// ISO 639-1 code (`"en"`, `"zh"`).
    pub code: &'static str,
    /// Code for Azure (`"zh-Hans"`, `"nb"`).
    azure: &'static str,
    /// Code for `MyMemory` (`"zh-CN"`).
    mymemory: &'static str,
    /// Its own name for itself (`"English"`, `"italiano"`).
    pub native: &'static str,
    /// Its name in each interface language, in the order of `Lang::ALL`.
    names: [&'static str; 24],
}

impl Language {
    /// Every language, by code.
    pub fn all() -> &'static [Self] {
        languages::LANGUAGES
    }

    pub fn by_code(code: &str) -> Option<&'static Self> {
        let code = code.trim().to_ascii_lowercase();
        let base = code.split(['-', '_']).next().unwrap_or_default();
        Self::all()
            .iter()
            .find(|l| l.code == base || l.azure.eq_ignore_ascii_case(&code) || l.mymemory == code)
    }

    /// The language an interface language is written in.
    pub fn of_lang(lang: Lang) -> &'static Self {
        Self::by_code(lang.code()).unwrap_or(&languages::LANGUAGES[0])
    }

    /// Its name in `lang`, as CLDR writes it (`"inglese"`, `"Englisch"`).
    pub fn name_in(&self, lang: Lang) -> &'static str {
        let index = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0);
        self.names[index]
    }

    /// Its name in the active language with a capital: `"Inglese"`.
    pub fn display_name(&self) -> String {
        capitalize(self.name_in(i18n::lang()))
    }
}

fn capitalize(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// What to translate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Request {
    /// `None`: the service detects it.
    pub source: Option<&'static Language>,
    pub target: &'static Language,
    pub text: String,
}

impl Request {
    /// The text as sent: trimmed and cut at [`MAX_CHARS`].
    fn sent_text(&self) -> &str {
        let text = self.text.trim();
        text.char_indices()
            .nth(MAX_CHARS)
            .map_or(text, |(i, _)| &text[..i])
    }
}

/// Who translated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    Azure,
    MyMemory,
}

impl Provider {
    /// The credit shown under the translation.
    pub const fn credit(self) -> &'static str {
        match self {
            Self::Azure => "Microsoft Translator",
            Self::MyMemory => "MyMemory",
        }
    }
}

/// A translated text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    pub text: String,
    /// The source language found by the service, when it was not given.
    pub detected: Option<&'static Language>,
    pub provider: Provider,
}

/// The state of a translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// Not downloaded yet.
    Pending,
    Ready(Arc<Translation>),
    /// `MyMemory`'s free daily allowance is used up (no Azure key).
    LimitReached,
    Failed(String),
}

#[derive(Debug, Clone)]
enum Outcome {
    Ready(Arc<Translation>),
    LimitReached,
    Failed(String),
}

#[derive(Debug)]
struct Cached {
    at: Instant,
    /// When it was last read, for the eviction.
    used: u64,
    outcome: Outcome,
}

#[derive(Debug, Default)]
struct Cache {
    requests: HashMap<Request, Cached>,
    clock: u64,
}

#[derive(Debug, Default)]
struct Shared {
    config: Mutex<TranslateConfig>,
    cache: Mutex<Cache>,
    /// Held during a download: one request at a time.
    in_flight: Mutex<()>,
}

/// In-memory cache of translations, shared by the UI's threads. Cloning
/// is cheap.
#[derive(Debug, Clone, Default)]
pub struct TranslateService(Arc<Shared>);

impl TranslateService {
    pub fn new(config: TranslateConfig) -> Self {
        let service = Self::default();
        service.set_config(config);
        service
    }

    /// Applies a changed `[translate]` section; cached failures are
    /// forgotten (a new key may fix them).
    pub fn set_config(&self, config: TranslateConfig) {
        let mut current = self.0.config.lock().unwrap_or_else(PoisonError::into_inner);
        // Another key or region: what `MyMemory` translated is asked again.
        let same_service = current.azure_key.expose().trim() == config.azure_key.expose().trim()
            && current.azure_region.trim() == config.azure_region.trim();
        *current = config;
        drop(current);
        let mut cache = self.0.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache
            .requests
            .retain(|_, c| same_service && matches!(c.outcome, Outcome::Ready(_)));
    }

    fn config(&self) -> TranslateConfig {
        self.0
            .config
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The cached state of `request`, and whether it must be downloaded.
    pub fn lookup(&self, request: &Request) -> (Lookup, bool) {
        if request.sent_text().is_empty() {
            return (Lookup::Pending, false);
        }
        let mut cache = self.0.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.clock += 1;
        let clock = cache.clock;
        let Some(cached) = cache.requests.get_mut(request) else {
            return (Lookup::Pending, true);
        };
        cached.used = clock;
        match &cached.outcome {
            Outcome::Ready(translation) => (Lookup::Ready(translation.clone()), false),
            Outcome::LimitReached => (Lookup::LimitReached, cached.at.elapsed() >= RETRY_AFTER),
            Outcome::Failed(error) => (
                Lookup::Failed(error.clone()),
                cached.at.elapsed() >= RETRY_AFTER,
            ),
        }
    }

    /// Opens the connection to the service that will be asked, while the
    /// text is being typed. Blocks: call it on a background thread.
    pub fn warm_up(&self, http: &dyn HttpClient) {
        let config = self.config();
        if config.azure_key.is_blank() {
            crate::platform::warm_up(http, mymemory::HOST_URL, &[]);
        } else {
            crate::platform::warm_up(http, azure::HOST_URL, &[]);
        }
    }

    /// Translates `request` and caches the outcome. Blocks (also while
    /// another download runs): call it on a background thread.
    pub fn fetch(&self, http: &dyn HttpClient, request: &Request) -> Lookup {
        let _one_at_a_time = self
            .0
            .in_flight
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // It may have been translated while waiting.
        let (lookup, stale) = self.lookup(request);
        if !stale {
            return lookup;
        }
        let outcome = match translate(http, &self.config(), request) {
            Ok(translation) => Outcome::Ready(Arc::new(translation)),
            Err(Failure::LimitReached) => Outcome::LimitReached,
            Err(Failure::InvalidKey) => Outcome::Failed(text().invalid_key.to_owned()),
            Err(Failure::Error(err)) => {
                log::warn!("translation to {}: {err}", request.target.code);
                Outcome::Failed(err.to_string())
            }
        };
        self.store(request, outcome);
        self.lookup(request).0
    }

    fn store(&self, request: &Request, outcome: Outcome) {
        let mut cache = self.0.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.requests.len() >= MAX_CACHED
            && !cache.requests.contains_key(request)
            && let Some(oldest) = cache
                .requests
                .iter()
                .min_by_key(|(_, c)| c.used)
                .map(|(k, _)| k.clone())
        {
            cache.requests.remove(&oldest);
        }
        cache.clock += 1;
        let used = cache.clock;
        cache.requests.insert(
            request.clone(),
            Cached {
                at: Instant::now(),
                used,
                outcome,
            },
        );
    }
}

enum Failure {
    LimitReached,
    /// Azure refused the key (HTTP 401).
    InvalidKey,
    Error(Error),
}

impl From<Error> for Failure {
    fn from(err: Error) -> Self {
        Self::Error(err)
    }
}

/// Azure with a key, `MyMemory` without one. When Azure fails the text is
/// not sent to `MyMemory`: who set a key chose Microsoft's service, and
/// `MyMemory` is a public translation memory with other terms.
fn translate(
    http: &dyn HttpClient,
    config: &TranslateConfig,
    request: &Request,
) -> Result<Translation, Failure> {
    let text = request.sent_text();
    let key = config.azure_key.expose().trim();
    log::info!(
        "translating {} characters with {}",
        text.chars().count(),
        if key.is_empty() {
            "MyMemory (no Azure key)"
        } else {
            "Azure Translator"
        }
    );
    if !key.is_empty() {
        return azure::translate(http, key, config.azure_region.trim(), request, text).map_err(
            |err| {
                log::warn!("Azure Translator: {err}");
                if matches!(err, Error::Http { status: 401, .. }) {
                    Failure::InvalidKey
                } else {
                    Failure::Error(err)
                }
            },
        );
    }
    let source = request
        .source
        .unwrap_or_else(|| mymemory_source(request.target));
    let translated = mymemory::translate(
        http,
        config.mymemory_email.trim(),
        source,
        request.target,
        text,
    )?;
    Ok(Translation {
        text: translated,
        detected: None,
        provider: Provider::MyMemory,
    })
}

/// `MyMemory` detects no language: the text is taken to be in the
/// interface language, or in English when that is the target.
fn mymemory_source(target: &Language) -> &'static Language {
    let own = Language::of_lang(i18n::lang());
    if own.code == target.code {
        Language::by_code(if target.code == "en" { "it" } else { "en" }).unwrap_or(own)
    } else {
        own
    }
}

/// The request for the text typed after a command's tag.
pub fn request(command: &Command, text: &str) -> Request {
    Request {
        source: command.source,
        target: command.target,
        text: text.to_owned(),
    }
}

#[cfg(test)]
mod tests;
