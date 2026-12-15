//! Weather forecasts, shown like macOS Spotlight (`meteo Roma`,
//! `weather in Denver`): a top hit with the current conditions and a side
//! panel with the next hours and days.
//!
//! Data comes from the free Open-Meteo APIs (forecast and GeoNames-based
//! geocoding, no key needed, CC BY 4.0, non-commercial use). Requests are
//! made by the UI on a background thread through [`WeatherService::fetch`];
//! the synchronous provider only reads the in-memory cache.

mod api;
mod days;
mod query;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub use query::{When, parse_query};

use crate::error::Result;
use crate::i18n;
use crate::platform::HttpClient;

/// Stable id of the weather row.
pub const WEATHER_ID: &str = "weather";
/// Credit required by the CC BY 4.0 licence of the data.
pub fn attribution() -> &'static str {
    i18n::t().weather_attribution
}

/// A forecast is downloaded again when older than this.
pub const FORECAST_MAX_AGE: Duration = Duration::from_mins(15);
/// After a failed download (offline), wait this long before retrying:
/// short, so that asking again soon after a passing failure works.
const RETRY_AFTER: Duration = Duration::from_secs(10);
/// Cached place names and forecasts kept in memory.
const MAX_CACHED: usize = 200;

/// A place found by the geocoder.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// "Roma, Lazio".
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// Conditions at one hour.
#[derive(Debug, Clone, PartialEq)]
pub struct Hour {
    /// The hour of the day (`15`); `None` for the current conditions.
    pub hour: Option<u8>,
    pub temperature: f64,
    /// WMO weather code.
    pub code: u8,
    pub is_day: bool,
}

/// Forecast for one day.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// 0 is Sunday.
    pub weekday: u8,
    pub is_today: bool,
    pub code: u8,
    /// Highest chance of precipitation in the day, in percent.
    pub precipitation: Option<u8>,
    pub max: f64,
    pub min: f64,
    /// Some hours spread over the day.
    pub hours: Vec<Hour>,
}

impl Hour {
    /// "Now" in the active language, otherwise the hour ("15").
    pub fn label(&self) -> String {
        self.hour
            .map_or_else(|| i18n::t().now.to_owned(), |h| format!("{h:02}"))
    }
}

impl Day {
    /// "Today", then the weekday, in the active language.
    pub fn label(&self) -> &'static str {
        let m = i18n::t();
        if self.is_today {
            m.today
        } else {
            m.weekdays[usize::from(self.weekday % 7)]
        }
    }
}

/// Everything the weather row and panel show for a place.
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub place: String,
    /// The current conditions first, then the next hours.
    pub hours: Vec<Hour>,
    /// Today first.
    pub days: Vec<Day>,
}

impl Weather {
    /// The current hour.
    pub fn now(&self) -> &Hour {
        &self.hours[0]
    }

    /// Today's forecast.
    pub fn today(&self) -> &Day {
        &self.days[0]
    }

    /// Index in [`Self::days`] of the day asked for, if forecast.
    pub fn day_index(&self, when: When) -> Option<usize> {
        match when {
            When::Offset(n) => Some(usize::from(n)).filter(|&i| i < self.days.len()),
            When::Weekday(w) => self.days.iter().position(|d| d.weekday == w),
        }
    }

    /// "Domenica · 14° / 6° · Pioggia", in the active language.
    pub fn day_summary(day: &Day) -> String {
        format!(
            "{} · {} / {} · {}",
            day.label(),
            format_temperature(day.max),
            format_temperature(day.min),
            describe(day.code)
        )
    }

    /// "12° · Partly cloudy", in the active language.
    pub fn summary(&self) -> String {
        let now = self.now();
        format!(
            "{} · {}",
            format_temperature(now.temperature),
            describe(now.code)
        )
    }
}

/// What is known about the weather of a place.
#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    /// Being downloaded (or never asked for).
    Pending,
    Ready(Arc<Weather>),
    NotFound,
    Failed(String),
}

#[derive(Debug, Clone)]
enum Entry {
    Ready(Arc<Weather>),
    NotFound,
    Failed(String),
}

#[derive(Debug, Default)]
struct Cache {
    /// By normalized place query.
    places: HashMap<String, Option<Place>>,
    /// By normalized place query.
    forecasts: HashMap<String, (Instant, Entry)>,
}

/// In-memory cache of geocoding and forecasts, shared by the provider and
/// the UI. Cloning is cheap.
#[derive(Debug, Clone, Default)]
pub struct WeatherService(Arc<Mutex<Cache>>);

fn key(place: &str) -> String {
    place.trim().to_lowercase()
}

impl WeatherService {
    /// The cached state of `place`, and whether it must be (re)downloaded.
    pub fn lookup(&self, place: &str) -> (Lookup, bool) {
        let cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match cache.forecasts.get(&key(place)) {
            None => (Lookup::Pending, true),
            Some((at, entry)) => {
                let age = at.elapsed();
                match entry {
                    Entry::Ready(weather) => {
                        (Lookup::Ready(weather.clone()), age >= FORECAST_MAX_AGE)
                    }
                    Entry::NotFound => (Lookup::NotFound, false),
                    Entry::Failed(error) => (Lookup::Failed(error.clone()), age >= RETRY_AFTER),
                }
            }
        }
    }

    /// Downloads the forecast of `place` (geocoding it first, once) and
    /// caches the outcome. Blocks: call it on a background thread.
    pub fn fetch(&self, http: &dyn HttpClient, place: &str) -> Lookup {
        let key = key(place);
        let entry = match self.resolve(http, &key) {
            Ok(None) => Entry::NotFound,
            Ok(Some(found)) => match download(http, &found) {
                Ok(weather) => Entry::Ready(Arc::new(weather)),
                Err(err) => {
                    log::warn!("weather forecast for {}: {err}", found.name);
                    Entry::Failed(err.to_string())
                }
            },
            Err(err) => {
                log::warn!("weather geocoding of {place:?}: {err}");
                Entry::Failed(err.to_string())
            }
        };
        let mut cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.forecasts.len() >= MAX_CACHED {
            cache.forecasts.clear();
        }
        // Keep a stale forecast rather than replace it with a failure.
        let keep_stale = matches!(entry, Entry::Failed(_))
            && matches!(cache.forecasts.get(&key), Some((_, Entry::Ready(_))));
        if !keep_stale {
            cache.forecasts.insert(key.clone(), (Instant::now(), entry));
        } else if let Some((at, _)) = cache.forecasts.get_mut(&key) {
            // Retry no sooner than `RETRY_AFTER`.
            *at = Instant::now()
                .checked_sub(FORECAST_MAX_AGE.saturating_sub(RETRY_AFTER))
                .unwrap_or(*at);
        }
        drop(cache);
        self.lookup(&key).0
    }

    fn resolve(&self, http: &dyn HttpClient, key: &str) -> Result<Option<Place>> {
        if let Some(place) = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .places
            .get(key)
        {
            return Ok(place.clone());
        }
        let body = http.get(&api::geocoding_url(key))?;
        let place = api::parse_geocoding(&body)?;
        let mut cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.places.len() >= MAX_CACHED {
            cache.places.clear();
        }
        cache.places.insert(key.to_owned(), place.clone());
        Ok(place)
    }
}

fn download(http: &dyn HttpClient, place: &Place) -> Result<Weather> {
    let body = http.get(&api::forecast_url(place))?;
    let weather = api::parse_forecast(&body, &place.name)?;
    log::info!("weather of {}: {}", place.name, weather.summary());
    Ok(weather)
}

/// "12°", "-3°" (never "-0°").
pub fn format_temperature(celsius: f64) -> String {
    // Adding +0.0 turns -0.0 into 0.0.
    format!("{:.0}°", celsius.round() + 0.0)
}

/// Description of a WMO weather code in the active language.
pub fn describe(code: u8) -> &'static str {
    i18n::t().condition(code)
}

/// Colour emoji (Segoe UI Emoji) for a WMO weather code.
pub fn icon(code: u8, is_day: bool) -> &'static str {
    match (code, is_day) {
        (0, true) => "☀️",
        (0 | 1, false) => "🌙",
        (1, true) => "🌤️",
        (2, true) => "⛅",
        (2 | 3, _) => "☁️",
        (45 | 48, _) => "🌫️",
        (51 | 53 | 55 | 80..=82, true) => "🌦️",
        (51..=67 | 80..=82, _) => "🌧️",
        (71..=77 | 85 | 86, _) => "🌨️",
        (95..=99, _) => "⛈️",
        _ => "🌡️",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    struct FakeHttp {
        geocoding: &'static str,
        forecast: Option<&'static str>,
        calls: Mutex<Vec<String>>,
    }

    impl HttpClient for FakeHttp {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            self.calls.lock().unwrap().push(url.to_owned());
            if url.contains("geocoding") {
                Ok(self.geocoding.as_bytes().to_vec())
            } else {
                self.forecast
                    .map(|f| f.as_bytes().to_vec())
                    .ok_or_else(|| Error::Platform("offline".into()))
            }
        }
    }

    fn http(forecast: Option<&'static str>) -> FakeHttp {
        FakeHttp {
            geocoding: api::tests::GEOCODING,
            forecast,
            calls: Mutex::default(),
        }
    }

    #[test]
    fn fetches_then_serves_from_cache() {
        let service = WeatherService::default();
        assert_eq!(service.lookup("Roma"), (Lookup::Pending, true));
        let http = http(Some(api::tests::FORECAST));
        let Lookup::Ready(weather) = service.fetch(&http, "Roma") else {
            panic!("no weather");
        };
        assert_eq!(weather.place, "Roma, Lazio");
        let (lookup, stale) = service.lookup("roma ");
        assert!(matches!(lookup, Lookup::Ready(_)));
        assert!(!stale);
        // A second fetch does not geocode again.
        service.fetch(&http, "roma");
        let calls = http.calls.lock().unwrap();
        assert_eq!(calls.iter().filter(|u| u.contains("geocoding")).count(), 1);
    }

    #[test]
    fn unknown_places_and_failures() {
        let service = WeatherService::default();
        let none = FakeHttp {
            geocoding: r#"{"generationtime_ms":0.5}"#,
            forecast: None,
            calls: Mutex::default(),
        };
        assert_eq!(service.fetch(&none, "Xyzzy"), Lookup::NotFound);
        assert_eq!(service.lookup("xyzzy"), (Lookup::NotFound, false));
        assert!(matches!(
            service.fetch(&http(None), "Roma"),
            Lookup::Failed(_)
        ));
        assert!(!service.lookup("Roma").1, "no immediate retry");
    }

    #[test]
    fn failures_keep_a_stale_forecast() {
        let service = WeatherService::default();
        service.fetch(&http(Some(api::tests::FORECAST)), "Roma");
        assert!(matches!(
            service.fetch(&http(None), "Roma"),
            Lookup::Ready(_)
        ));
    }

    #[test]
    fn formats() {
        let _it = i18n::scoped(i18n::Lang::It);
        assert_eq!(format_temperature(12.4), "12°");
        assert_eq!(format_temperature(-0.3), "0°");
        assert_eq!(format_temperature(-2.6), "-3°");
        assert_eq!(describe(2), "Parzialmente nuvoloso");
        assert_eq!(icon(0, false), "🌙");
        assert_eq!(icon(63, true), "🌧️");
    }
}
