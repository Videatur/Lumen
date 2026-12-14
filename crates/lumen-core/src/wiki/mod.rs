//! Wikipedia summaries, shown like the knowledge panel of macOS Spotlight
//! (`wiki Bugatti Veyron`, `chi è Dante`): a top hit with the article's
//! title and short description, and a side panel with its picture and
//! introduction.
//!
//! Only explicit questions are sent (see [`parse_query`]). Articles come
//! from the Wikipedia of the active language, then from the English one;
//! the text is CC BY-SA, credited in the panel. Requests are made by the UI
//! on a background thread through [`WikiService::fetch`]; the synchronous
//! provider only reads the in-memory cache.

mod api;
mod facts;
mod query;
mod text;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub use facts::Fact;
pub use query::parse_query;
pub use text::{WikiText, of, text};

use crate::i18n::{self, Lang};
use crate::platform::HttpClient;

/// Stable id of the Wikipedia row.
pub const WIKI_ID: &str = "wiki";

/// An article is downloaded again when older than this.
const MAX_AGE: Duration = Duration::from_hours(24);
/// After a failed download (offline), wait this long before retrying.
const RETRY_AFTER: Duration = Duration::from_mins(1);
/// Articles kept in memory (a few KB of text and a ~20 KB picture each).
const MAX_CACHED: usize = 32;

/// The picture of an article, as downloaded (JPEG, PNG or WebP).
#[derive(Debug, Clone, PartialEq)]
pub struct Thumbnail {
    /// Where it was downloaded from; also its key in the picture cache.
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub bytes: Arc<[u8]>,
}

/// What the Wikipedia row and panel show.
#[derive(Debug, Clone, PartialEq)]
pub struct Article {
    pub title: String,
    /// Short description ("autovettura del 2005 prodotta dalla Bugatti").
    pub description: Option<String>,
    /// The first sentences of the introduction, as plain text.
    pub extract: String,
    /// The article on the web, opened by Enter.
    pub url: String,
    pub thumbnail: Option<Thumbnail>,
    /// Key facts from Wikidata, possibly none.
    pub facts: Vec<Fact>,
}

impl Article {
    /// The row's subtitle: the short description, else the introduction.
    pub fn summary(&self) -> &str {
        self.description.as_deref().unwrap_or(&self.extract)
    }
}

/// What is known about a topic.
#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    /// Being downloaded (or never asked for).
    Pending,
    Ready(Arc<Article>),
    NotFound,
    Failed(String),
}

#[derive(Debug, Clone)]
enum Entry {
    Ready(Arc<Article>),
    NotFound,
    Failed(String),
}

/// In-memory cache of articles by topic, shared by the provider and the
/// UI. Cloning is cheap.
#[derive(Debug, Clone, Default)]
pub struct WikiService(Arc<Mutex<HashMap<String, (Instant, Entry)>>>);

fn key(topic: &str) -> String {
    topic.trim().to_lowercase()
}

impl WikiService {
    /// The cached state of `topic`, and whether it must be (re)downloaded.
    pub fn lookup(&self, topic: &str) -> (Lookup, bool) {
        let cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match cache.get(&key(topic)) {
            None => (Lookup::Pending, true),
            Some((at, entry)) => {
                let age = at.elapsed();
                match entry {
                    Entry::Ready(article) => (Lookup::Ready(article.clone()), age >= MAX_AGE),
                    Entry::NotFound => (Lookup::NotFound, age >= MAX_AGE),
                    Entry::Failed(error) => (Lookup::Failed(error.clone()), age >= RETRY_AFTER),
                }
            }
        }
    }

    /// Opens the connection to the Wikipedia of the active language while
    /// the topic is being typed (see [`crate::platform::warm_up`]).
    /// Blocks: call it on a background thread.
    pub fn warm_up(&self, http: &dyn HttpClient) {
        let url = format!("https://{}.wikipedia.org/w/api.php", i18n::lang().code());
        crate::platform::warm_up(http, &url, &[]);
    }

    /// Downloads the article about `topic` (in the active language, then in
    /// English) with its picture, and caches the outcome. Blocks: call it
    /// on a background thread.
    pub fn fetch(&self, http: &dyn HttpClient, topic: &str) -> Lookup {
        let key = key(topic);
        let entry = match find(http, topic) {
            Ok(Some(article)) => Entry::Ready(Arc::new(article)),
            Ok(None) => Entry::NotFound,
            Err(err) => {
                log::warn!("Wikipedia search for {topic:?}: {err}");
                Entry::Failed(err.to_string())
            }
        };
        let mut cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= MAX_CACHED {
            cache.clear();
        }
        // Keep an old article rather than replace it with a failure.
        let keep_stale = matches!(entry, Entry::Failed(_))
            && matches!(cache.get(&key), Some((_, Entry::Ready(_))));
        if !keep_stale {
            cache.insert(key.clone(), (Instant::now(), entry));
        } else if let Some((at, _)) = cache.get_mut(&key) {
            // Retry no sooner than `RETRY_AFTER`.
            *at = Instant::now()
                .checked_sub(MAX_AGE.saturating_sub(RETRY_AFTER))
                .unwrap_or(*at);
        }
        drop(cache);
        self.lookup(&key).0
    }
}

/// The Wikipedias to search, in order: the active language, then English.
fn languages() -> impl Iterator<Item = Lang> {
    let active = i18n::lang();
    std::iter::once(active).chain((active != Lang::En).then_some(Lang::En))
}

fn find(http: &dyn HttpClient, topic: &str) -> crate::Result<Option<Article>> {
    for lang in languages() {
        let body = http.get(&api::search_url(lang.code(), topic))?;
        let Some(found) = api::parse_search(&body)? else {
            continue;
        };
        // The picture and the facts are downloaded at the same time. The
        // text is enough: either one that fails is left out.
        let (thumbnail, facts) = std::thread::scope(|scope| {
            let thumbnail = scope.spawn(|| download_thumbnail(http, found.thumbnail.clone()));
            let facts = found.item.as_deref().map_or_else(Vec::new, |item| {
                facts::fetch(http, item).unwrap_or_else(|err| {
                    log::warn!("Wikidata facts of {item}: {err}");
                    Vec::new()
                })
            });
            (thumbnail.join().ok().flatten(), facts)
        });
        log::info!("Wikipedia ({}): {}", lang.code(), found.title);
        return Ok(Some(Article {
            title: found.title,
            description: found.description,
            extract: found.extract,
            url: found.url,
            thumbnail,
            facts,
        }));
    }
    Ok(None)
}

fn download_thumbnail(http: &dyn HttpClient, thumb: Option<api::Thumb>) -> Option<Thumbnail> {
    let thumb = thumb?;
    match http.get(&thumb.source) {
        Ok(bytes) => Some(Thumbnail {
            url: thumb.source,
            width: thumb.width,
            height: thumb.height,
            bytes: bytes.into(),
        }),
        Err(err) => {
            log::warn!("Wikipedia picture {}: {err}", thumb.source);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    /// Answers searches on the Wikipedias in `found` with an article, the
    /// others with nothing; `None` is offline.
    struct FakeHttp {
        found: Option<&'static [&'static str]>,
        calls: Mutex<Vec<String>>,
    }

    impl HttpClient for FakeHttp {
        fn get(&self, url: &str) -> crate::Result<Vec<u8>> {
            self.calls.lock().unwrap().push(url.to_owned());
            let found = self
                .found
                .ok_or_else(|| Error::Platform("offline".into()))?;
            if url.contains("thumb.wikimedia.org") {
                return Ok(vec![1, 2, 3]);
            }
            if url.contains("wikidata.org") {
                let body = if url.contains("props=claims") {
                    facts::tests::CLAIMS
                } else {
                    facts::tests::LABELS
                };
                return Ok(body.as_bytes().to_vec());
            }
            if found
                .iter()
                .any(|lang| url.starts_with(&format!("https://{lang}.")))
            {
                Ok(api::tests::SEARCH.as_bytes().to_vec())
            } else {
                Ok(br#"{"batchcomplete":true}"#.to_vec())
            }
        }
    }

    fn http(found: Option<&'static [&'static str]>) -> FakeHttp {
        FakeHttp {
            found,
            calls: Mutex::default(),
        }
    }

    #[test]
    fn fetches_then_serves_from_cache() {
        let _it = i18n::scoped(Lang::It);
        let service = WikiService::default();
        assert_eq!(service.lookup("Veyron"), (Lookup::Pending, true));
        let http = http(Some(&["it"]));
        let Lookup::Ready(article) = service.fetch(&http, "Veyron") else {
            panic!("no article");
        };
        assert_eq!(article.title, "Bugatti Veyron");
        assert_eq!(
            article.summary(),
            "autovettura del 2005 prodotta dalla Bugatti"
        );
        assert_eq!(article.url, "https://it.wikipedia.org/wiki/Bugatti_Veyron");
        assert_eq!(&*article.thumbnail.as_ref().unwrap().bytes, &[1, 2, 3]);
        let (lookup, stale) = service.lookup(" veyron");
        assert!(matches!(lookup, Lookup::Ready(_)));
        assert!(!stale);
        assert_eq!(article.facts.len(), 5);
        assert_eq!(article.facts[4].value, "1.888 kg");
        assert_eq!(
            http.calls.lock().unwrap().len(),
            4,
            "search, picture, claims, labels"
        );
    }

    #[test]
    fn falls_back_to_english() {
        let _it = i18n::scoped(Lang::It);
        let service = WikiService::default();
        let http = http(Some(&["en"]));
        assert!(matches!(service.fetch(&http, "Veyron"), Lookup::Ready(_)));
        let calls = http.calls.lock().unwrap();
        assert!(calls[0].starts_with("https://it.wikipedia.org/"));
        assert!(calls[1].starts_with("https://en.wikipedia.org/"));
    }

    #[test]
    fn unknown_topics_and_failures() {
        let _it = i18n::scoped(Lang::It);
        let service = WikiService::default();
        assert_eq!(service.fetch(&http(Some(&[])), "Xyzzy"), Lookup::NotFound);
        assert_eq!(service.lookup("xyzzy"), (Lookup::NotFound, false));
        assert!(matches!(
            service.fetch(&http(None), "Dante"),
            Lookup::Failed(_)
        ));
        assert!(!service.lookup("Dante").1, "no immediate retry");
    }

    #[test]
    fn failures_keep_an_old_article() {
        let _it = i18n::scoped(Lang::It);
        let service = WikiService::default();
        service.fetch(&http(Some(&["it"])), "Veyron");
        assert!(matches!(
            service.fetch(&http(None), "Veyron"),
            Lookup::Ready(_)
        ));
    }
}
