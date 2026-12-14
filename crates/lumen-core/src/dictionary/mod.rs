//! Word definitions from Wiktionary (`definisci casa`, `define house`):
//! a top hit with the word and its first sense, and a side panel with the
//! numbered senses and an example of each.
//!
//! Only explicit questions are sent (see [`parse_query`]). Definitions come
//! from the Wiktionary of the active language, read by a small parser per
//! edition (see the `parse` module); for the other languages, or a word the edition
//! lacks, from the English Wiktionary's definition API (in English). The
//! text is CC BY-SA, credited in the panel. Requests are made by the UI on
//! a background thread through [`DictionaryService::fetch`], one at a time
//! and never again before a `Retry-After`; the synchronous provider only
//! reads the in-memory cache.

mod api;
mod parse;
mod query;
mod text;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub use api::article_url;
pub use parse::{Entry, RichText, Sense};
pub use query::parse_query;
pub use text::{DictionaryText, of, text};

use crate::Error;
use crate::i18n::{self, Lang};
use crate::platform::HttpClient;

/// Stable id of the dictionary row.
pub const DICTIONARY_ID: &str = "dictionary";

/// A definition is downloaded again when older than this.
const MAX_AGE: Duration = Duration::from_hours(1);
/// After a failed download (offline), wait this long before retrying.
const RETRY_AFTER: Duration = Duration::from_mins(1);
/// Words kept in memory; the least recently used goes first.
const MAX_CACHED: usize = 100;

/// What the dictionary row and panel show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// The page's title: the word as the dictionary writes it.
    pub word: String,
    /// At least one, each with at least one sense.
    pub entries: Vec<Entry>,
    /// IPA without slashes (`ˈkasa`), when the page gives it.
    pub pronunciation: Option<String>,
    /// Where the word comes from, when the page says.
    pub etymology: Option<RichText>,
    /// The page on the web, opened by Enter.
    pub url: String,
    /// The name of the Wiktionary it comes from ("Wikizionario").
    pub source: &'static str,
    /// From the English Wiktionary while the interface is in another
    /// language.
    pub in_english: bool,
}

impl Definition {
    /// The first sense, for the row.
    pub fn summary(&self) -> &str {
        self.entries
            .first()
            .and_then(|e| e.senses.first())
            .map_or("", |s| s.definition.as_str())
    }

    /// The first `max` senses as plain text, copied by Ctrl+Enter.
    pub fn to_text(&self, max: usize) -> String {
        let mut out = self.word.clone();
        let mut left = max;
        for entry in &self.entries {
            if left == 0 {
                break;
            }
            out.push('\n');
            if !entry.part_of_speech.is_empty() {
                let _ = writeln!(out, "\n{}", entry.part_of_speech);
            }
            for (i, sense) in entry.senses.iter().take(left).enumerate() {
                let _ = writeln!(out, "{}. {}", i + 1, sense.definition);
            }
            left = left.saturating_sub(entry.senses.len());
        }
        out.trim_end().to_owned()
    }
}

/// What is known about a word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// Being downloaded (or never asked for).
    Pending,
    Ready(Arc<Definition>),
    NotFound,
    Failed(String),
}

#[derive(Debug, Clone)]
enum Outcome {
    Ready(Arc<Definition>),
    NotFound,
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
    words: HashMap<String, Cached>,
    clock: u64,
    /// No request before this (HTTP 429).
    paused_until: Option<Instant>,
}

#[derive(Debug, Default)]
struct Shared {
    cache: Mutex<Cache>,
    /// Held during a download: one request at a time.
    in_flight: Mutex<()>,
}

/// In-memory cache of definitions by word, shared by the provider and the
/// UI. Cloning is cheap.
#[derive(Debug, Clone, Default)]
pub struct DictionaryService(Arc<Shared>);

/// The cache key: the language matters, the definitions are in it.
fn key(word: &str) -> String {
    format!("{}:{}", i18n::lang().code(), word.trim().to_lowercase())
}

impl DictionaryService {
    /// The cached state of `word`, and whether it must be (re)downloaded.
    pub fn lookup(&self, word: &str) -> (Lookup, bool) {
        let mut cache = self.0.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.clock += 1;
        let clock = cache.clock;
        let Some(cached) = cache.words.get_mut(&key(word)) else {
            return (Lookup::Pending, true);
        };
        cached.used = clock;
        let age = cached.at.elapsed();
        match &cached.outcome {
            Outcome::Ready(definition) => (Lookup::Ready(definition.clone()), age >= MAX_AGE),
            Outcome::NotFound => (Lookup::NotFound, age >= MAX_AGE),
            Outcome::Failed(error) => (Lookup::Failed(error.clone()), age >= RETRY_AFTER),
        }
    }

    /// Opens the connection to the Wiktionary that will be asked first
    /// while the word is being typed (see [`crate::platform::warm_up`]).
    /// Blocks: call it on a background thread.
    pub fn warm_up(&self, http: &dyn HttpClient) {
        let lang = i18n::lang();
        let code = if parse::supports(lang) {
            lang.code()
        } else {
            "en"
        };
        let url = format!("https://{code}.wiktionary.org/w/api.php");
        crate::platform::warm_up(http, &url, &[]);
    }

    /// Downloads the definition of `word` and caches the outcome. Blocks
    /// (also while another download runs): call it on a background thread.
    pub fn fetch(&self, http: &dyn HttpClient, word: &str) -> Lookup {
        let _one_at_a_time = self
            .0
            .in_flight
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // It may have been downloaded while waiting.
        let (lookup, stale) = self.lookup(word);
        if !stale {
            return lookup;
        }
        let paused = {
            let cache = self.0.cache.lock().unwrap_or_else(PoisonError::into_inner);
            cache
                .paused_until
                .is_some_and(|until| Instant::now() < until)
        };
        let outcome = if paused {
            Outcome::Failed("Wiktionary: too many requests, retrying later".into())
        } else {
            match find(http, word) {
                Ok(Some(definition)) => Outcome::Ready(Arc::new(definition)),
                Ok(None) => Outcome::NotFound,
                Err(err) => {
                    log::warn!("Wiktionary definition of {word:?}: {err}");
                    if let Error::TooManyRequests { retry_after, .. } = &err {
                        let wait = retry_after
                            .unwrap_or(RETRY_AFTER)
                            .min(Duration::from_hours(1));
                        let mut cache = self.0.cache.lock().unwrap_or_else(PoisonError::into_inner);
                        cache.paused_until = Some(Instant::now() + wait);
                    }
                    Outcome::Failed(err.to_string())
                }
            }
        };
        self.store(word, outcome);
        self.lookup(word).0
    }

    fn store(&self, word: &str, outcome: Outcome) {
        let key = key(word);
        let mut cache = self.0.cache.lock().unwrap_or_else(PoisonError::into_inner);
        // Keep an old definition rather than replace it with a failure.
        if matches!(outcome, Outcome::Failed(_))
            && let Some(cached) = cache.words.get_mut(&key)
            && matches!(cached.outcome, Outcome::Ready(_))
        {
            // Retry no sooner than `RETRY_AFTER`.
            cached.at = Instant::now()
                .checked_sub(MAX_AGE.saturating_sub(RETRY_AFTER))
                .unwrap_or(cached.at);
            return;
        }
        if cache.words.len() >= MAX_CACHED
            && !cache.words.contains_key(&key)
            && let Some(oldest) = cache
                .words
                .iter()
                .min_by_key(|(_, c)| c.used)
                .map(|(k, _)| k.clone())
        {
            cache.words.remove(&oldest);
        }
        cache.clock += 1;
        let used = cache.clock;
        cache.words.insert(
            key,
            Cached {
                at: Instant::now(),
                used,
                outcome,
            },
        );
    }
}

/// The page of `word` on the Wiktionary of the active language (or the
/// English one), for "open in the browser" when nothing was found.
pub fn search_url(word: &str) -> String {
    let lang = i18n::lang();
    let edition = if parse::supports(lang) {
        lang
    } else {
        Lang::En
    };
    article_url(edition.code(), word)
}

/// `word` as typed, in lower case and capitalized (German nouns): the
/// titles tried, in order.
fn spellings(word: &str) -> Vec<String> {
    let word = word.trim();
    let mut out = vec![word.to_owned()];
    for spelling in [word.to_lowercase(), parse::capitalize(&word.to_lowercase())] {
        if !out.contains(&spelling) {
            out.push(spelling);
        }
    }
    out
}

fn find(http: &dyn HttpClient, word: &str) -> crate::Result<Option<Definition>> {
    let lang = i18n::lang();
    let spellings = spellings(word);
    if parse::supports(lang) {
        for spelling in &spellings {
            let body = http.get(&api::page_url(lang.code(), spelling))?;
            let Some((title, wikitext)) = api::parse_page(&body)? else {
                continue;
            };
            let page = parse::parse(lang, &wikitext, &title);
            if page.entries.is_empty() {
                log::info!(
                    "Wiktionary ({}): {title} has no {} section that could be read",
                    lang.code(),
                    lang.code()
                );
                continue;
            }
            log::info!("Wiktionary ({}): {title}", lang.code());
            return Ok(Some(Definition {
                url: article_url(lang.code(), &title),
                word: title,
                entries: page.entries,
                pronunciation: page.pronunciation,
                etymology: page.etymology,
                source: text().source,
                in_english: false,
            }));
        }
    }
    for spelling in &spellings {
        let body = match http.get(&api::definition_url(spelling)) {
            Ok(body) => body,
            Err(Error::Http { status: 404, .. }) => continue,
            Err(err) => return Err(err),
        };
        let entries = api::parse_definitions(&body, lang.code())?;
        if entries.is_empty() {
            continue;
        }
        log::info!("Wiktionary (en definitions): {spelling}");
        let english = english_page(http, spelling);
        return Ok(Some(Definition {
            word: spelling.clone(),
            entries,
            pronunciation: english.pronunciation,
            etymology: english.etymology,
            url: article_url("en", spelling),
            source: "Wiktionary",
            in_english: lang != Lang::En,
        }));
    }
    Ok(None)
}

/// The pronunciation and origin of an English word, which the definitions
/// API leaves out, read from the English page; empty when the word is not
/// English or the page cannot be read.
fn english_page(http: &dyn HttpClient, word: &str) -> parse::Page {
    let page = http
        .get(&api::page_url("en", word))
        .and_then(|body| api::parse_page(&body))
        .ok()
        .flatten()
        .map_or_default(|(title, wikitext)| parse::parse(Lang::En, &wikitext, &title));
    if page.entries.is_empty() {
        parse::Page::default()
    } else {
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers like Wiktionary: the Italian edition knows the pages in
    /// `it_pages`, the English definitions API those in `en_pages`;
    /// `offline` fails everything.
    struct FakeHttp {
        it_pages: &'static [&'static str],
        en_pages: &'static [&'static str],
        status: Option<u16>,
        calls: Mutex<Vec<String>>,
    }

    impl HttpClient for FakeHttp {
        fn get(&self, url: &str) -> crate::Result<Vec<u8>> {
            self.calls.lock().unwrap().push(url.to_owned());
            match self.status {
                Some(429) => {
                    return Err(Error::TooManyRequests {
                        url: url.to_owned(),
                        retry_after: Some(Duration::from_secs(30)),
                    });
                }
                Some(status) => {
                    return Err(Error::Http {
                        status,
                        url: url.to_owned(),
                    });
                }
                None => {}
            }
            if let Some(page) = url.strip_prefix("https://it.wiktionary.org/w/api.php?") {
                let page = page.rsplit("page=").next().unwrap_or_default();
                return Ok(if self.it_pages.contains(&page) {
                    let wikitext = include_str!("fixtures/it_casa.wikitext");
                    serde_json::json!({"parse": {"title": page, "wikitext": wikitext}})
                        .to_string()
                        .into_bytes()
                } else {
                    br#"{"error":{"code":"missingtitle"}}"#.to_vec()
                });
            }
            if let Some(word) =
                url.strip_prefix("https://en.wiktionary.org/api/rest_v1/page/definition/")
                && self.en_pages.contains(&word)
            {
                return Ok(api::tests::DEFINITIONS.as_bytes().to_vec());
            }
            Err(Error::Http {
                status: 404,
                url: url.to_owned(),
            })
        }
    }

    fn http(it_pages: &'static [&'static str], en_pages: &'static [&'static str]) -> FakeHttp {
        FakeHttp {
            it_pages,
            en_pages,
            status: None,
            calls: Mutex::default(),
        }
    }

    #[test]
    fn fetches_then_serves_from_cache() {
        let _it = i18n::scoped(Lang::It);
        let service = DictionaryService::default();
        assert_eq!(service.lookup("casa"), (Lookup::Pending, true));
        let http = http(&["casa"], &[]);
        let Lookup::Ready(definition) = service.fetch(&http, "Casa") else {
            panic!("no definition");
        };
        assert_eq!(definition.word, "casa");
        assert!(definition.summary().starts_with("(architettura) edificio"));
        assert_eq!(definition.url, "https://it.wiktionary.org/wiki/casa");
        assert_eq!(definition.source, "Wikizionario");
        assert!(!definition.in_english);
        assert_eq!(http.calls.lock().unwrap().len(), 2, "Casa, then casa");
        let (lookup, stale) = service.lookup(" CASA");
        assert!(matches!(lookup, Lookup::Ready(_)));
        assert!(!stale);
        let text = definition.to_text(2);
        assert!(
            text.starts_with("casa\n\nsostantivo\n1. (architettura)"),
            "{text}"
        );
        assert!(text.contains("\n2. dimora"));
        assert!(!text.contains("\n3. "));
    }

    #[test]
    fn falls_back_to_english_definitions() {
        let _it = i18n::scoped(Lang::It);
        let service = DictionaryService::default();
        let http = http(&[], &["house"]);
        let Lookup::Ready(definition) = service.fetch(&http, "house") else {
            panic!("no definition");
        };
        assert!(definition.in_english);
        assert_eq!(definition.source, "Wiktionary");
        assert_eq!(definition.url, "https://en.wiktionary.org/wiki/house");
        assert_eq!(definition.summary(), "A structure built as an abode.");
        let calls = http.calls.lock().unwrap();
        assert!(calls[0].starts_with("https://it.wiktionary.org/"));
        // The definitions, then the English page for the pronunciation.
        assert!(calls[calls.len() - 2].starts_with("https://en.wiktionary.org/api/rest_v1/"));
        assert!(calls[calls.len() - 1].starts_with("https://en.wiktionary.org/w/api.php"));
    }

    #[test]
    fn unsupported_languages_ask_english_definitions_only() {
        let _sv = i18n::scoped(Lang::Sv);
        let service = DictionaryService::default();
        let http = http(&[], &["hus"]);
        let Lookup::Ready(definition) = service.fetch(&http, "hus") else {
            panic!("no definition");
        };
        assert_eq!(definition.summary(), "house", "the Swedish entry");
        let calls = http.calls.lock().unwrap();
        assert!(calls[0].starts_with("https://en.wiktionary.org/api/rest_v1/"));
        assert_eq!(calls.len(), 2, "the definitions and the English page");
        assert!(definition.pronunciation.is_none(), "not an English word");
        assert_eq!(search_url("hus"), "https://en.wiktionary.org/wiki/hus");
    }

    #[test]
    fn unknown_words_and_failures() {
        let _it = i18n::scoped(Lang::It);
        let service = DictionaryService::default();
        assert_eq!(service.fetch(&http(&[], &[]), "xqzzy"), Lookup::NotFound);
        assert_eq!(service.lookup("xqzzy"), (Lookup::NotFound, false));
        let offline = FakeHttp {
            status: Some(503),
            ..http(&[], &[])
        };
        assert!(matches!(
            service.fetch(&offline, "albero"),
            Lookup::Failed(_)
        ));
        assert!(!service.lookup("albero").1, "no immediate retry");
    }

    #[test]
    fn too_many_requests_pauses_every_word() {
        let _it = i18n::scoped(Lang::It);
        let service = DictionaryService::default();
        let limited = FakeHttp {
            status: Some(429),
            ..http(&[], &[])
        };
        assert!(matches!(service.fetch(&limited, "uno"), Lookup::Failed(_)));
        let fine = http(&["casa"], &[]);
        assert!(matches!(service.fetch(&fine, "casa"), Lookup::Failed(_)));
        assert!(
            fine.calls.lock().unwrap().is_empty(),
            "paused: nothing sent"
        );
    }

    #[test]
    fn keeps_the_most_recently_used_words() {
        let _it = i18n::scoped(Lang::It);
        let service = DictionaryService::default();
        for i in 0..MAX_CACHED {
            service.store(&format!("w{i}"), Outcome::NotFound);
        }
        service.lookup("w0");
        service.store("new", Outcome::NotFound);
        assert_eq!(service.lookup("w0").0, Lookup::NotFound);
        assert_eq!(service.lookup("w1").0, Lookup::Pending, "evicted");
        assert_eq!(service.lookup("new").0, Lookup::NotFound);
    }
}
