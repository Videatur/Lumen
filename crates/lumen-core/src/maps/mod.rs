//! Places on a map, like macOS Spotlight (`mappa Colosseo`, `dov'è Walt
//! Disney World`, or `mappa` + <kbd>Tab</kbd> then the place): a row per
//! place found, and a side panel with the map, the name, phone, website,
//! address, category and opening hours, and buttons for directions.
//!
//! Only a keyword asks for a place (see [`parse_query`]): nothing typed
//! without one leaves the machine. Places come from Geoapify (geocoding and
//! place details, data © `OpenStreetMap` contributors) with the user's own
//! free key (`[maps] geoapify_key`), the map from its raster tiles (see
//! [`tiles`]).
//!
//! Requests are made by the UI on a background thread through
//! [`MapService::search`] and [`MapService::details`]; the synchronous
//! provider only reads the in-memory cache.

mod geoapify;
mod query;
mod text;
pub mod tiles;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub use geoapify::{parse_details, parse_search};
pub use query::{PlaceQuery, parse_query, split_keyword};
pub use text::{Category, MapText, of, text};

use crate::error::Error;
use crate::i18n::{self, Lang};
use crate::platform::HttpClient;
use crate::secret::Secret;
use crate::{Action, ItemKind, SearchItem, SystemCommand};

/// Id of the row shown while a search has no places to list (loading,
/// nothing found, no key).
pub const STATUS_ID: &str = "place:status";
/// Prefix of the id of a place's row (`place:<Geoapify place id>`).
const ROW_PREFIX: &str = "place:";

/// Places found and their details are asked again after this.
const MAX_AGE: Duration = Duration::from_hours(1);
/// After a failed request (offline), wait this long before retrying.
const RETRY_AFTER: Duration = Duration::from_secs(30);
/// Without a `Retry-After`, a 429 pauses the requests this long.
const DEFAULT_PAUSE: Duration = Duration::from_mins(1);
/// Searches and details kept in memory, each.
const MAX_CACHED: usize = 64;
/// Places listed for a search.
pub const MAX_PLACES: usize = 5;

/// A place explicitly asked for is the top hit, like the weather.
const TOP_SCORE: u32 = 10_000;

/// The `[maps]` section of `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MapsConfig {
    /// Map keywords are recognized.
    pub enabled: bool,
    /// Free Geoapify key (<https://myprojects.geoapify.com>); empty: the
    /// row asks for one. Encrypted in the file (see [`crate::secret`]).
    pub geoapify_key: Secret,
}

impl Default for MapsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            geoapify_key: Secret::default(),
        }
    }
}

/// A rectangle of latitudes and longitudes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

/// A place found by a search.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// Geoapify's place id, for its details.
    pub id: String,
    /// "Colosseo"; the first line of the address for an address.
    pub name: String,
    /// The rest of the address: "Piazza del Colosseo, 1, 00184 Roma RM, Italia".
    pub address: String,
    pub lat: f64,
    pub lon: f64,
    /// What kind of place it is.
    pub category: Category,
    /// The area it covers, when larger than a point (a city, a country).
    pub bbox: Option<BBox>,
}

impl Place {
    /// The id of its row.
    pub fn row_id(&self) -> String {
        format!("{ROW_PREFIX}{}", self.id)
    }

    /// Name and address on one line, as copied.
    pub fn full_address(&self) -> String {
        if self.address.is_empty() {
            self.name.clone()
        } else if self.name.is_empty() || self.address.starts_with(&self.name) {
            self.address.clone()
        } else {
            format!("{}, {}", self.name, self.address)
        }
    }

    /// The place in Google Maps.
    pub fn map_url(&self) -> String {
        format!(
            "https://www.google.com/maps/search/?api=1&query={}",
            self.coordinates()
        )
    }

    /// Directions from where the user is to the place.
    pub fn directions_to_url(&self) -> String {
        format!(
            "https://www.google.com/maps/dir/?api=1&destination={}",
            self.coordinates()
        )
    }

    /// Directions from the place to somewhere else.
    pub fn directions_from_url(&self) -> String {
        format!(
            "https://www.google.com/maps/dir/?api=1&origin={}",
            self.coordinates()
        )
    }

    /// "41.890210,12.492231".
    fn coordinates(&self) -> String {
        format!("{:.6},{:.6}", self.lat, self.lon)
    }
}

/// What Geoapify knows beyond the search result.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    pub phone: Option<String>,
    pub website: Option<String>,
    /// As written in `OpenStreetMap`: "Mo-Su 09:00-19:15".
    pub opening_hours: Option<String>,
    /// Geoapify's categories (`tourism.sights`), most general first.
    pub categories: Vec<String>,
}

/// Why a request failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Offline, or an unexpected answer.
    Unavailable,
    /// HTTP 401/403: the key is wrong or switched off.
    InvalidKey,
    /// HTTP 429: the daily allowance is used up, or too many requests.
    RateLimited,
}

impl Failure {
    /// The message shown, in the active language.
    pub fn message(self) -> &'static str {
        let t = text();
        match self {
            Self::Unavailable => t.unavailable,
            Self::InvalidKey => t.invalid_key,
            Self::RateLimited => t.rate_limited,
        }
    }

    fn of(err: &Error) -> Self {
        match err {
            Error::TooManyRequests { .. } | Error::Http { status: 429, .. } => Self::RateLimited,
            Error::Http {
                status: 401 | 403, ..
            } => Self::InvalidKey,
            _ => Self::Unavailable,
        }
    }
}

/// What is known about a search.
#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    /// Being downloaded (or never asked for).
    Pending,
    Ready(Arc<Vec<Place>>),
    NotFound,
    Failed(Failure),
}

/// What is known about a place's details.
#[derive(Debug, Clone, PartialEq)]
pub enum DetailsLookup {
    Pending,
    Ready(Arc<Details>),
    Failed(Failure),
}

type Cache<T> = Arc<Mutex<HashMap<String, (Instant, T)>>>;

/// In-memory cache of searches ([`PlaceQuery::key`]) and of place details
/// (by place id), shared by the provider and the UI. Cloning is cheap.
#[derive(Debug, Clone, Default)]
pub struct MapService {
    searches: Cache<Lookup>,
    details: Cache<DetailsLookup>,
    /// After a 429, no request is made before this.
    paused_until: Arc<Mutex<Option<Instant>>>,
}

impl MapService {
    /// The cached state of `query`, and whether it must be (re)downloaded.
    pub fn lookup(&self, query: &PlaceQuery) -> (Lookup, bool) {
        let cache = self.searches.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((at, lookup)) = cache.get(&query.key()) else {
            if self.is_paused() {
                return (Lookup::Failed(Failure::RateLimited), false);
            }
            return (Lookup::Pending, true);
        };
        let max_age = if matches!(lookup, Lookup::Failed(_)) {
            RETRY_AFTER
        } else {
            MAX_AGE
        };
        (lookup.clone(), at.elapsed() >= max_age && !self.is_paused())
    }

    /// The cached details of the place `id`, and whether they must be
    /// (re)downloaded.
    pub fn details_lookup(&self, id: &str) -> (DetailsLookup, bool) {
        let cache = self.details.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((at, lookup)) = cache.get(id) else {
            if self.is_paused() {
                return (DetailsLookup::Failed(Failure::RateLimited), false);
            }
            return (DetailsLookup::Pending, true);
        };
        let max_age = if matches!(lookup, DetailsLookup::Failed(_)) {
            RETRY_AFTER
        } else {
            MAX_AGE
        };
        (lookup.clone(), at.elapsed() >= max_age && !self.is_paused())
    }

    fn is_paused(&self) -> bool {
        self.paused_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|until| Instant::now() < until)
    }

    /// Opens the connection to Geoapify while the place is being typed
    /// (see [`crate::platform::warm_up`]). Blocks: call it on a background
    /// thread.
    pub fn warm_up(&self, http: &dyn HttpClient) {
        crate::platform::warm_up(http, geoapify::HOME, &[]);
    }

    /// Searches the places asked for by `query` and caches the outcome.
    /// Blocks: call it on a background thread.
    pub fn search(&self, http: &dyn HttpClient, key: &str, query: &PlaceQuery) -> Lookup {
        let lang = i18n::lang();
        let url = geoapify::search_url(&query.text, lang, home_country(lang), key);
        let lookup = match http.get(&url).and_then(|body| parse_search(&body)) {
            Ok(places) if places.is_empty() => Lookup::NotFound,
            Ok(places) => {
                log::info!("places for {:?}: {}", query.text, places.len());
                Lookup::Ready(Arc::new(places))
            }
            Err(err) => {
                self.pause_on(&err);
                log::warn!("places for {:?}: {err}", query.text);
                Lookup::Failed(Failure::of(&err))
            }
        };
        store(&self.searches, query.key(), lookup.clone());
        lookup
    }

    /// Downloads the details of the place `id` and caches them.
    /// Blocks: call it on a background thread.
    pub fn details(&self, http: &dyn HttpClient, key: &str, id: &str) -> DetailsLookup {
        let url = geoapify::details_url(id, i18n::lang(), key);
        let lookup = match http.get(&url).and_then(|body| parse_details(&body)) {
            Ok(details) => DetailsLookup::Ready(Arc::new(details)),
            Err(err) => {
                self.pause_on(&err);
                log::warn!("details of a place: {err}");
                DetailsLookup::Failed(Failure::of(&err))
            }
        };
        store(&self.details, id.to_owned(), lookup.clone());
        lookup
    }

    /// Honours a 429: no request until its `Retry-After` has passed.
    fn pause_on(&self, err: &Error) {
        let pause = match err {
            Error::TooManyRequests { retry_after, .. } => retry_after.unwrap_or(DEFAULT_PAUSE),
            Error::Http { status: 429, .. } => DEFAULT_PAUSE,
            _ => return,
        };
        *self
            .paused_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + pause);
    }
}

/// Caches `value` under `key`, dropping the oldest entry when full.
fn store<T>(cache: &Cache<T>, key: String, value: T) {
    let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if cache.len() >= MAX_CACHED
        && !cache.contains_key(&key)
        && let Some(oldest) = cache
            .iter()
            .min_by_key(|(_, (at, _))| *at)
            .map(|(k, _)| k.clone())
    {
        cache.remove(&oldest);
    }
    cache.insert(key, (Instant::now(), value));
}

/// The rows of a search: one per place (the first one the top hit), or a
/// single row saying what is going on.
pub fn rows(query: &PlaceQuery, lookup: &Lookup, has_key: bool) -> Vec<SearchItem> {
    let t = text();
    let status = |title: String, subtitle: String, action: Action| {
        vec![SearchItem {
            id: STATUS_ID.to_owned(),
            title,
            subtitle,
            kind: ItemKind::Place,
            action,
            secondary_action: None,
            score: TOP_SCORE,
        }]
    };
    if !has_key {
        // Enter opens the settings, where the key is typed.
        return status(
            t.no_key.to_owned(),
            t.no_key_detail.to_owned(),
            Action::System(SystemCommand::LumenSettings),
        );
    }
    let search_url = || {
        Action::OpenUrl(format!(
            "https://www.google.com/maps/search/?api=1&query={}",
            crate::util::percent_encode(&query.text)
        ))
    };
    match lookup {
        Lookup::Ready(places) => places
            .iter()
            .enumerate()
            .map(|(i, place)| SearchItem {
                id: place.row_id(),
                title: place.name.clone(),
                subtitle: place.address.clone(),
                kind: ItemKind::Place,
                action: Action::OpenUrl(place.map_url()),
                secondary_action: Some(Action::CopyToClipboard(place.full_address())),
                #[allow(clippy::cast_possible_truncation, reason = "at most five places")]
                score: TOP_SCORE - i as u32,
            })
            .collect(),
        Lookup::Pending => status(query.text.clone(), t.loading.to_owned(), search_url()),
        Lookup::NotFound => status(query.text.clone(), t.not_found.to_owned(), search_url()),
        Lookup::Failed(failure) => status(
            query.text.clone(),
            failure.message().to_owned(),
            search_url(),
        ),
    }
}

/// The place shown by the row `id`, among the places found.
pub fn place_of<'a>(lookup: &'a Lookup, id: &str) -> Option<&'a Place> {
    let Lookup::Ready(places) = lookup else {
        return None;
    };
    places.iter().find(|p| p.row_id() == id)
}

/// The ISO country of the interface language, which Geoapify prefers
/// (not only) when a name is ambiguous.
fn home_country(lang: Lang) -> Option<&'static str> {
    Some(match lang {
        Lang::Bg => "bg",
        Lang::Cs => "cz",
        Lang::Da => "dk",
        Lang::De => "de",
        Lang::El => "gr",
        Lang::Es => "es",
        Lang::Et => "ee",
        Lang::Fi => "fi",
        Lang::Fr => "fr",
        Lang::Ga => "ie",
        Lang::Hr => "hr",
        Lang::Hu => "hu",
        Lang::It => "it",
        Lang::Lt => "lt",
        Lang::Lv => "lv",
        Lang::Mt => "mt",
        Lang::Nl => "nl",
        Lang::Pl => "pl",
        Lang::Pt => "pt",
        Lang::Ro => "ro",
        Lang::Sk => "sk",
        Lang::Sl => "si",
        Lang::Sv => "se",
        Lang::En => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Result;
    use crate::i18n::scoped;

    /// Answers from the fixtures, counting requests.
    #[derive(Default)]
    struct Fake {
        asked: Mutex<Vec<String>>,
        status: Option<u16>,
    }

    impl HttpClient for Fake {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            self.asked.lock().unwrap().push(url.to_owned());
            if let Some(status) = self.status {
                return Err(if status == 429 {
                    Error::TooManyRequests {
                        url: String::new(),
                        retry_after: Some(Duration::from_secs(120)),
                    }
                } else {
                    Error::Http {
                        status,
                        url: String::new(),
                    }
                });
            }
            let body: &[u8] =
                if url.contains("/v1/geocode/autocomplete") && url.contains("Colosseo") {
                    include_bytes!("testdata/search_colosseo.json")
                } else if url.contains("/v1/geocode/autocomplete") {
                    br#"{"results":[],"query":{}}"#
                } else if url.contains("/v2/place-details") {
                    include_bytes!("testdata/details_colosseo.json")
                } else {
                    panic!("unexpected {url}");
                };
            Ok(body.to_vec())
        }
    }

    fn query(text: &str) -> PlaceQuery {
        PlaceQuery {
            text: text.to_owned(),
        }
    }

    #[test]
    fn search_then_cache() {
        let _it = scoped(Lang::It);
        let service = MapService::default();
        let http = Fake::default();
        let q = query("Colosseo");
        assert_eq!(service.lookup(&q), (Lookup::Pending, true));
        let Lookup::Ready(places) = service.search(&http, "k", &q) else {
            panic!("no places");
        };
        assert_eq!(places[0].name, "Colosseo");
        let asked = http.asked.lock().unwrap()[0].clone();
        assert!(asked.contains("lang=it"), "{asked}");
        assert!(asked.contains("bias=countrycode:it"), "{asked}");
        assert!(asked.contains("apiKey=k"), "{asked}");
        let (cached, again) = service.lookup(&q);
        assert!(matches!(cached, Lookup::Ready(_)));
        assert!(!again);
        // Same search in another case: same entry.
        assert!(!service.lookup(&query("colosseo ")).1);
    }

    #[test]
    fn nothing_found() {
        let service = MapService::default();
        let q = query("xqzv");
        assert_eq!(service.search(&Fake::default(), "k", &q), Lookup::NotFound);
        assert_eq!(service.lookup(&q), (Lookup::NotFound, false));
    }

    #[test]
    fn rate_limit_pauses_every_request() {
        let service = MapService::default();
        let http = Fake {
            status: Some(429),
            ..Fake::default()
        };
        let q = query("Colosseo");
        assert_eq!(
            service.search(&http, "k", &q),
            Lookup::Failed(Failure::RateLimited)
        );
        // Neither this search nor another one is asked again for now.
        assert!(!service.lookup(&q).1);
        assert_eq!(
            service.lookup(&query("Roma")),
            (Lookup::Failed(Failure::RateLimited), false)
        );
        assert!(!service.details_lookup("x").1);
    }

    #[test]
    fn wrong_key() {
        let http = Fake {
            status: Some(401),
            ..Fake::default()
        };
        assert_eq!(
            MapService::default().details(&http, "k", "x"),
            DetailsLookup::Failed(Failure::InvalidKey)
        );
    }

    #[test]
    fn details_are_cached() {
        let service = MapService::default();
        let http = Fake::default();
        let DetailsLookup::Ready(details) = service.details(&http, "k", "abc") else {
            panic!("no details");
        };
        assert_eq!(details.phone.as_deref(), Some("+39 06 3996 7700"));
        assert!(matches!(
            service.details_lookup("abc"),
            (DetailsLookup::Ready(_), false)
        ));
    }

    #[test]
    fn rows_of_a_search() {
        let _it = scoped(Lang::It);
        let service = MapService::default();
        let q = query("Colosseo");
        let lookup = service.search(&Fake::default(), "k", &q);
        let rows = rows(&q, &lookup, true);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].title, "Colosseo");
        assert_eq!(rows[0].score, TOP_SCORE);
        assert!(rows[1].score < rows[0].score);
        assert_eq!(
            rows[0].action,
            Action::OpenUrl(
                "https://www.google.com/maps/search/?api=1&query=41.890210,12.492231".into()
            )
        );
        assert_eq!(
            rows[0].secondary_action,
            Some(Action::CopyToClipboard(
                "Colosseo, Piazza del Colosseo, 1, 00184 Roma RM, Italia".into()
            ))
        );
        let place = place_of(&lookup, &rows[0].id).unwrap();
        assert_eq!(
            place.directions_to_url(),
            "https://www.google.com/maps/dir/?api=1&destination=41.890210,12.492231"
        );
        assert_eq!(
            place.directions_from_url(),
            "https://www.google.com/maps/dir/?api=1&origin=41.890210,12.492231"
        );
    }

    #[test]
    fn rows_without_key_or_places() {
        let _it = scoped(Lang::It);
        let q = query("Colosseo");
        let no_key = rows(&q, &Lookup::Pending, false);
        assert_eq!(no_key.len(), 1);
        assert_eq!(
            no_key[0].action,
            Action::System(SystemCommand::LumenSettings)
        );
        assert!(no_key[0].subtitle.contains("myprojects.geoapify.com"));
        let pending = rows(&q, &Lookup::Pending, true);
        assert_eq!(pending[0].id, STATUS_ID);
        assert_eq!(pending[0].subtitle, text().loading);
        let limited = rows(&q, &Lookup::Failed(Failure::RateLimited), true);
        assert_eq!(limited[0].subtitle, text().rate_limited);
    }
}
