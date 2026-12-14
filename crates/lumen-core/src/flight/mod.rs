//! Flight status, shown like macOS Spotlight (`BA251`, `volo AZ610`): a
//! row with the airline and route, and a side panel with a map, status,
//! airports, terminals, gates and times.
//!
//! Only a known flight number is looked up (see [`parse_query`]); a code
//! typed in lower case (`ba251`) only when its row is selected. The data
//! comes from the public `FlightStats` pages (`[flights] flightstats`, on
//! by default, personal use: see the `flightstats` module), or with the user's own
//! `AeroDataBox` key (`[flights] aerodatabox_key`) from `AeroDataBox`
//! first. When neither knows the flight, the live position from `adsb.fi`
//! is shown without a route. Airport positions are from `OurAirports`
//! (public domain). Airline codes are from `OpenFlights` (`ODbL`);
//! the map is Natural Earth (public domain).
//!
//! Requests are made by the UI on a background thread through
//! [`FlightService::fetch`]; the synchronous provider only reads the
//! in-memory cache.

mod airports;
mod code;
mod flightstats;
pub mod geo;
mod sources;
mod text;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use jiff::SignedDuration;
pub use jiff::Timestamp;
pub use jiff::civil::Date;
use jiff::civil::DateTime;

pub use code::{Airline, FlightCode, parse_query};
pub use geo::LatLon;
pub use text::{FlightText, of, text};

use crate::config::FlightsConfig;
use crate::error::{Error, Result};
use crate::platform::HttpClient;

/// Stable id of the flight row.
pub const FLIGHT_ID: &str = "flight";

/// A flight that is flying (or about to) is downloaded again after this.
const LIVE_MAX_AGE: Duration = Duration::from_mins(2);
/// With an `AeroDataBox` key: its free quota is small.
const KEYED_MAX_AGE: Duration = Duration::from_mins(5);
/// A flight that landed, was cancelled or is far away.
const IDLE_MAX_AGE: Duration = Duration::from_mins(30);
/// After a failed download (offline), wait this long before retrying.
const RETRY_AFTER: Duration = Duration::from_mins(1);
const MAX_CACHED: usize = 64;
/// The page of a day is asked directly for this long after it was found;
/// then the current day's page is asked again (the next flight may be the
/// one that matters).
const DAY_PAGE_MAX_AGE: Duration = Duration::from_hours(3);
/// Delays up to this many minutes count as on time, as in airline
/// statistics.
const ON_TIME_MINUTES: i64 = 15;

/// A time at an airport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    pub utc: Timestamp,
    /// The airport's local date and time.
    pub local: DateTime,
}

/// The departure or arrival end of a flight.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Endpoint {
    /// IATA code ("LHR"), else ICAO.
    pub code: String,
    /// "London".
    pub city: String,
    /// "London Heathrow Airport".
    pub name: String,
    pub location: Option<LatLon>,
    pub terminal: Option<String>,
    pub gate: Option<String>,
    pub scheduled: Option<Moment>,
    /// Revised, predicted or actual (runway) time.
    pub expected: Option<Moment>,
}

impl Endpoint {
    /// The best known time: expected, else scheduled.
    pub fn time(&self) -> Option<Moment> {
        self.expected.or(self.scheduled)
    }

    /// Minutes of delay of the expected time (negative when early).
    pub fn delay_minutes(&self) -> Option<i64> {
        let (s, e) = (self.scheduled?, self.expected?);
        Some(e.utc.duration_since(s.utc).as_mins())
    }
}

/// Where the flight is in its day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Scheduled,
    CheckIn,
    Boarding,
    GateClosed,
    Departed,
    EnRoute,
    Approaching,
    Landed,
    Cancelled,
    Diverted,
    /// Live position on the ground (free data, no status).
    OnGround,
    /// Free data and the aircraft is not being received.
    NoLiveData,
    Unknown,
}

impl Phase {
    /// The aircraft is between the two airports.
    pub fn is_flying(self) -> bool {
        matches!(self, Self::Departed | Self::EnRoute | Self::Approaching)
    }

    fn has_departed(self) -> bool {
        self.is_flying() || matches!(self, Self::Landed | Self::Diverted)
    }

    /// The flight landed, was cancelled or diverted.
    pub fn is_over(self) -> bool {
        matches!(self, Self::Landed | Self::Cancelled | Self::Diverted)
    }
}

/// The last received position of the aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Live {
    pub position: LatLon,
    /// Course over ground, degrees from north.
    pub track: Option<f64>,
    pub altitude_ft: Option<f64>,
    pub speed_kmh: Option<f64>,
    pub on_ground: bool,
}

/// The aircraft flying the flight, when known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plane {
    /// "Airbus A-330-300".
    pub model: Option<String>,
    /// "N820NW".
    pub registration: Option<String>,
}

/// Where the data came from, credited in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `adsb.fi`: the live position only.
    Free,
    AeroDataBox,
    /// The public `FlightStats` pages (opt-in).
    FlightStats,
}

impl Source {
    /// The credit line shown under the panel.
    pub fn credit(self) -> &'static str {
        match self {
            Self::Free => "adsb.fi",
            Self::AeroDataBox => "AeroDataBox",
            Self::FlightStats => "FlightStats",
        }
    }
}

/// How the status should look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warning,
    Bad,
    Neutral,
}

/// Everything the flight row and panel show.
#[derive(Debug, Clone, PartialEq)]
pub struct Flight {
    /// "BA251".
    pub number: String,
    pub airline: String,
    pub origin: Endpoint,
    pub destination: Endpoint,
    pub phase: Phase,
    pub live: Option<Live>,
    pub plane: Option<Plane>,
    /// The path flown so far, oldest first (may be empty).
    pub flown: Vec<LatLon>,
    pub source: Source,
    /// `false` when only the live aircraft is known (`adsb.fi`): `origin`
    /// and `destination` are then empty.
    pub route_known: bool,
}

impl Flight {
    /// "In volo – In orario", in the active language, and its tone.
    pub fn status(&self) -> (String, Tone) {
        let t = text();
        let (phase, tone) = match self.phase {
            Phase::Scheduled => (t.scheduled, Tone::Neutral),
            Phase::CheckIn => (t.check_in, Tone::Neutral),
            Phase::Boarding => (t.boarding, Tone::Good),
            Phase::GateClosed => (t.gate_closed, Tone::Neutral),
            Phase::Departed => (t.departed_status, Tone::Good),
            Phase::EnRoute => (t.en_route, Tone::Good),
            Phase::Approaching => (t.approaching, Tone::Good),
            Phase::Landed => (t.landed, Tone::Good),
            Phase::Cancelled => return (t.cancelled.to_owned(), Tone::Bad),
            Phase::Diverted => return (t.diverted.to_owned(), Tone::Bad),
            Phase::OnGround => return (t.on_ground.to_owned(), Tone::Neutral),
            Phase::NoLiveData => return (t.no_live_data.to_owned(), Tone::Neutral),
            Phase::Unknown => return (t.unknown.to_owned(), Tone::Neutral),
        };
        // Punctuality of the next event: arrival once departed.
        let next = if self.phase.has_departed() {
            &self.destination
        } else {
            &self.origin
        };
        match next.delay_minutes() {
            Some(late) if late > ON_TIME_MINUTES => (
                format!(
                    "{phase} – {}",
                    crate::i18n::fill(t.delayed, format_duration(late * 60))
                ),
                Tone::Warning,
            ),
            Some(_) => (format!("{phase} – {}", t.on_time), tone),
            None => (phase.to_owned(), tone),
        }
    }

    /// Time left until arrival, while flying; `true` when estimated from
    /// the position and speed rather than given by the airline.
    pub fn remaining(&self, now: Timestamp) -> Option<(SignedDuration, bool)> {
        if !self.phase.is_flying() {
            return None;
        }
        if let Some(arrival) = self.destination.time() {
            let left = arrival.utc.duration_since(now);
            return left.is_positive().then_some((left, false));
        }
        let live = self.live?;
        let speed = live.speed_kmh.filter(|s| *s > 100.0)?;
        let km = geo::distance_km(live.position, self.destination.location?);
        #[allow(clippy::cast_possible_truncation, reason = "hours of flight")]
        let secs = (km / speed * 3600.0) as i64;
        Some((SignedDuration::from_secs(secs), true))
    }

    /// Where to draw the aircraft: the live position, else (while flying)
    /// the point of the route reached by the elapsed share of the times.
    pub fn aircraft(&self, now: Timestamp) -> Option<(LatLon, f64)> {
        if let Some(live) = self.live.filter(|_| !self.phase.is_over()) {
            let course = live.track.or_else(|| {
                let to = self.destination.location?;
                Some(geo::bearing(live.position, to))
            })?;
            return Some((live.position, course));
        }
        let (from, to) = (self.origin.location?, self.destination.location?);
        if !self.phase.is_flying() {
            return None;
        }
        let (dep, arr) = (self.origin.time()?.utc, self.destination.time()?.utc);
        let total = arr.duration_since(dep).as_secs_f64();
        let share = (now.duration_since(dep).as_secs_f64() / total).clamp(0.0, 1.0);
        if !share.is_finite() {
            return None;
        }
        let arc = geo::great_circle(from, to, 100);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "0..=100"
        )]
        let i = (share * 100.0).round() as usize;
        let here = arc[i.min(99)];
        let next = arc[(i + 1).min(100)];
        let here_wrapped = LatLon::new(here.lat, geo::unwrap_lon(0.0, here.lon));
        Some((here_wrapped, geo::bearing(here, next)))
    }

    /// "Londra LHR → Santiago SCL", or "Rotta sconosciuta".
    pub fn route(&self) -> String {
        if !self.route_known {
            return text().route_unknown.to_owned();
        }
        format!(
            "{} {} → {} {}",
            self.origin.city, self.origin.code, self.destination.city, self.destination.code
        )
    }
}

/// The user's date today, for [`format_moment`].
pub fn local_today() -> Date {
    jiff::tz::TimeZone::system()
        .to_datetime(Timestamp::now())
        .date()
}

/// "13 h 36 min", "45 min".
pub fn format_duration(seconds: i64) -> String {
    let t = crate::world_clock::text();
    let minutes = (seconds.max(0) + 30) / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    if h == 0 {
        format!("{m} {}", t.minutes)
    } else if m == 0 {
        format!("{h} {}", t.hours)
    } else {
        format!("{h} {} {m} {}", t.hours, t.minutes)
    }
}

/// The airport's local time: "Oggi 22:09", "Domani 09:34" (relative to
/// the user's `today`), else the date and time.
pub fn format_moment(moment: Moment, today: Date) -> String {
    let clock = crate::world_clock::text();
    let date = moment.local.date();
    let hour = u8::try_from(moment.local.hour()).unwrap_or(0);
    let minute = u8::try_from(moment.local.minute()).unwrap_or(0);
    let time = crate::i18n::format_time(hour, minute);
    let day = match date.since(today).map(|span| span.get_days()) {
        Ok(0) => clock.today,
        Ok(1) => clock.tomorrow,
        Ok(-1) => clock.yesterday,
        _ => {
            return crate::i18n::format_datetime(
                u16::try_from(date.year()).unwrap_or(2000),
                u8::try_from(date.month()).unwrap_or(1),
                u8::try_from(date.day()).unwrap_or(1),
                hour,
                minute,
            );
        }
    };
    format!("{day} {time}")
}

/// What is known about a flight number.
#[derive(Debug, Clone, PartialEq)]
pub enum Lookup {
    /// Being downloaded (or never asked for).
    Pending,
    Ready(Arc<Flight>),
    NotFound,
    Failed(String),
}

#[derive(Debug, Clone)]
enum Entry {
    Ready(Arc<Flight>),
    NotFound,
    Failed(String),
}

/// In-memory cache of flights by IATA flight number, shared by the
/// provider and the UI. Cloning is cheap.
#[derive(Debug, Clone, Default)]
pub struct FlightService {
    flights: Arc<Mutex<HashMap<String, (Instant, Entry)>>>,
    days: Days,
}

/// The `FlightStats` page (of a given day) last used for each flight
/// number, so that a refresh asks it directly instead of the page of the
/// current UTC day and then the right one.
#[derive(Debug, Clone, Default)]
struct Days(Arc<Mutex<HashMap<String, (Instant, String)>>>);

impl Days {
    fn get(&self, number: &str) -> Option<String> {
        let days = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        days.get(number)
            .filter(|(at, _)| at.elapsed() < DAY_PAGE_MAX_AGE)
            .map(|(_, url)| url.clone())
    }

    fn set(&self, number: String, url: String) {
        let mut days = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if days.len() >= MAX_CACHED {
            days.clear();
        }
        days.insert(number, (Instant::now(), url));
    }
}

impl FlightService {
    /// The cached state of `code`, and whether it must be (re)downloaded.
    pub fn lookup(&self, code: &FlightCode) -> (Lookup, bool) {
        let cache = self.flights.lock().unwrap_or_else(PoisonError::into_inner);
        match cache.get(&code.iata()) {
            None => (Lookup::Pending, true),
            Some((at, entry)) => {
                let age = at.elapsed();
                match entry {
                    Entry::Ready(flight) => {
                        let max_age = if flight.phase.is_over() {
                            IDLE_MAX_AGE
                        } else if flight.source != Source::Free {
                            KEYED_MAX_AGE
                        } else {
                            LIVE_MAX_AGE
                        };
                        (Lookup::Ready(flight.clone()), age >= max_age)
                    }
                    Entry::NotFound => (Lookup::NotFound, age >= IDLE_MAX_AGE),
                    Entry::Failed(error) => (Lookup::Failed(error.clone()), age >= RETRY_AFTER),
                }
            }
        }
    }

    /// Opens the connection to `FlightStats` while a flight number is
    /// being typed, so that the lookup does not wait for the TLS handshake
    /// (400–700 ms; see [`crate::platform::warm_up`]). Blocks: call it on
    /// a background thread.
    pub fn warm_up(&self, http: &dyn HttpClient, config: &FlightsConfig) {
        if config.flightstats {
            crate::platform::warm_up(http, flightstats::HOME, flightstats::HEADERS);
        }
    }

    /// Downloads the status of `code` and caches the outcome. Blocks: call
    /// it on a background thread.
    pub fn fetch(
        &self,
        http: &dyn HttpClient,
        config: &FlightsConfig,
        code: &FlightCode,
    ) -> Lookup {
        let key = code.iata();
        let entry = match find(http, config, code, Timestamp::now(), &self.days) {
            Ok(Some(flight)) => {
                log::info!("flight {key}: {} ({:?})", flight.route(), flight.phase);
                Entry::Ready(Arc::new(flight))
            }
            Ok(None) => Entry::NotFound,
            Err(err) => {
                log::warn!("flight {key}: {err}");
                Entry::Failed(err.to_string())
            }
        };
        let mut cache = self.flights.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= MAX_CACHED {
            cache.clear();
        }
        // Keep the last status rather than replace it with a failure.
        let keep_stale = matches!(entry, Entry::Failed(_))
            && matches!(cache.get(&key), Some((_, Entry::Ready(_))));
        if keep_stale {
            if let Some((at, _)) = cache.get_mut(&key) {
                *at = Instant::now()
                    .checked_sub(LIVE_MAX_AGE.saturating_sub(RETRY_AFTER))
                    .unwrap_or(*at);
            }
        } else {
            cache.insert(key.clone(), (Instant::now(), entry));
        }
        drop(cache);
        self.lookup(code).0
    }
}

fn is_not_found(err: &Error) -> bool {
    matches!(
        err,
        Error::Http {
            status: 404 | 204,
            ..
        }
    )
}

/// `AeroDataBox` first when a key is set, then `FlightStats` when on, each
/// falling back to the next if it fails or does not know the flight; last
/// the live position alone.
fn find(
    http: &dyn HttpClient,
    config: &FlightsConfig,
    code: &FlightCode,
    now: Timestamp,
    days: &Days,
) -> Result<Option<Flight>> {
    if !config.aerodatabox_key.trim().is_empty() {
        match find_keyed(http, config, code, now) {
            Ok(Some(flight)) => return Ok(Some(flight)),
            Ok(None) => log::info!("AeroDataBox does not know {}", code.iata()),
            Err(err) => log::warn!("AeroDataBox for {}: {err}", code.iata()),
        }
    }
    if config.flightstats {
        match find_flightstats(http, code, now, days) {
            Ok(Some(flight)) => return Ok(Some(flight)),
            Ok(None) => log::info!("FlightStats does not know {}", code.iata()),
            Err(err) => log::warn!("FlightStats for {}: {err}", code.iata()),
        }
    }
    find_live(http, code)
}

/// The flight of the day that matters now from the `FlightStats` pages: the
/// page of the current day, then, if another day's flight is closer to
/// now (one in the air since yesterday), that one.
fn find_flightstats(
    http: &dyn HttpClient,
    code: &FlightCode,
    now: Timestamp,
    days: &Days,
) -> Result<Option<Flight>> {
    let get = |url: &str| match http.get_with_headers(url, flightstats::HEADERS) {
        Ok(body) => flightstats::parse(&body).map(Some),
        Err(err) if is_not_found(&err) => Ok(None),
        Err(err) => Err(err),
    };
    let number = code.iata();
    let mut url = days.get(&number).unwrap_or_else(|| flightstats::url(code));
    let Some(mut page) = get(&url)? else {
        return Ok(None);
    };
    if let Some(closer_url) = page.closest(now)
        && let Some(closer) = get(&closer_url)?
        && closer.flight.is_some()
    {
        page = closer;
        url = closer_url;
    }
    days.set(number, url);
    let Some(status) = page.flight else {
        return Ok(None);
    };
    Ok(Some(Flight {
        number: if status.number.is_empty() {
            code.iata()
        } else {
            status.number
        },
        airline: status
            .airline
            .unwrap_or_else(|| code.airline.name.to_owned()),
        origin: status.origin,
        destination: status.destination,
        phase: status.phase,
        live: status.live,
        plane: status.plane,
        flown: status.flown,
        source: Source::FlightStats,
        route_known: true,
    }))
}

fn find_keyed(
    http: &dyn HttpClient,
    config: &FlightsConfig,
    code: &FlightCode,
    now: Timestamp,
) -> Result<Option<Flight>> {
    let (url, headers) = sources::aerodatabox_request(config, &code.iata());
    let headers: Vec<(&str, &str)> = headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
    let body = match http.get_with_headers(&url, &headers) {
        Ok(body) => body,
        Err(err) if is_not_found(&err) => return Ok(None),
        Err(err) => return Err(err),
    };
    let Some(status) = closest(sources::parse_aerodatabox(&body)?, now) else {
        return Ok(None);
    };
    Ok(Some(Flight {
        number: status.number,
        airline: status
            .airline
            .unwrap_or_else(|| code.airline.name.to_owned()),
        origin: status.origin,
        destination: status.destination,
        phase: status.phase,
        live: status.live,
        plane: status.plane,
        flown: Vec::new(),
        source: Source::AeroDataBox,
        route_known: true,
    }))
}

/// The flight of the day that matters now: the one flying, else the one
/// whose departure-to-arrival span is closest to now.
fn closest(flights: Vec<sources::Status>, now: Timestamp) -> Option<sources::Status> {
    flights.into_iter().min_by_key(|f| {
        if f.phase.is_flying() {
            return 0;
        }
        let start = f.origin.time().map(|m| m.utc);
        let end = f.destination.time().map(|m| m.utc).or(start);
        match (start, end) {
            (Some(start), Some(_)) if now < start => start.duration_since(now).as_secs(),
            (Some(_), Some(end)) if now > end => now.duration_since(end).as_secs(),
            (Some(_), Some(_)) => 0,
            _ => i64::MAX,
        }
    })
}

/// The aircraft flying `code` now, from `adsb.fi`, without a route.
fn find_live(http: &dyn HttpClient, code: &FlightCode) -> Result<Option<Flight>> {
    let Some(callsign) = code.icao() else {
        return Ok(None);
    };
    let found = match http.get(&sources::adsbfi_url(&callsign)) {
        Ok(body) => sources::parse_adsbfi(&body)?,
        Err(err) if is_not_found(&err) => None,
        Err(err) => return Err(err),
    };
    let Some((live, plane)) = found else {
        return Ok(None);
    };
    Ok(Some(Flight {
        number: code.iata(),
        airline: code.airline.name.to_owned(),
        origin: Endpoint::default(),
        destination: Endpoint::default(),
        phase: if live.on_ground {
            Phase::OnGround
        } else {
            Phase::EnRoute
        },
        live: Some(live),
        plane: Some(plane),
        flown: Vec::new(),
        source: Source::Free,
        route_known: false,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    const NOBODY: &str = r#"{"ac":[],"msg":"No error"}"#;
    /// DAL300 over North Dakota on 2026-12-14, flying Salt Lake City → Paris.
    const DAL300_ADSBFI: &str = r#"{"ac":[{"hex":"ab321c","flight":"DAL300  ","lat":48.142555,"lon":-101.437331,"alt_baro":35000,"gs":464.7,"track":40.37,"seen_pos":0.1,"r":"N820NW","t":"A333","desc":"AIRBUS A-330-300"}],"msg":"No error","now":1797209556001,"total":1}"#;

    struct FakeHttp {
        adsbfi: &'static str,
        aerodatabox: Option<&'static str>,
        flightstats: Option<&'static str>,
        calls: Mutex<Vec<String>>,
    }

    impl HttpClient for FakeHttp {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            self.calls.lock().unwrap().push(url.to_owned());
            if url.contains("flightstats") {
                self.flightstats
                    .map(|b| b.as_bytes().to_vec())
                    .ok_or_else(|| Error::Http {
                        status: 404,
                        url: url.to_owned(),
                    })
            } else if url.contains("adsb.fi") {
                Ok(self.adsbfi.as_bytes().to_vec())
            } else {
                Err(Error::Platform("offline".into()))
            }
        }

        fn get_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>> {
            if headers.is_empty() || url.contains("flightstats") {
                return self.get(url);
            }
            self.calls.lock().unwrap().push(url.to_owned());
            assert_eq!(headers[0], ("x-api-market-key", "secret"));
            self.aerodatabox
                .map(|b| b.as_bytes().to_vec())
                .ok_or_else(|| Error::Http {
                    status: 429,
                    url: url.to_owned(),
                })
        }

        fn warm_up(&self, url: &str, headers: &[(&str, &str)]) {
            assert!(headers.iter().any(|(name, _)| *name == "User-Agent"));
            self.calls.lock().unwrap().push(format!("HEAD {url}"));
        }
    }

    fn http(
        adsbfi: &'static str,
        aerodatabox: Option<&'static str>,
        flightstats: Option<&'static str>,
    ) -> FakeHttp {
        FakeHttp {
            adsbfi,
            aerodatabox,
            flightstats,
            calls: Mutex::default(),
        }
    }

    fn ba251() -> FlightCode {
        let _en = scoped(Lang::En);
        parse_query("BA251").unwrap()
    }

    fn dl300() -> FlightCode {
        let _en = scoped(Lang::En);
        parse_query("DL300").unwrap()
    }

    fn keyed() -> FlightsConfig {
        FlightsConfig {
            aerodatabox_key: "secret".into(),
            ..FlightsConfig::default()
        }
    }

    #[test]
    fn flightstats_data() {
        let _it = scoped(Lang::It);
        assert!(FlightsConfig::default().flightstats, "on by default");
        let service = FlightService::default();
        assert_eq!(service.lookup(&dl300()), (Lookup::Pending, true));
        let http = http(NOBODY, None, Some(flightstats::tests::DL300_EN_ROUTE));
        let now: Timestamp = "2026-12-14T01:20:00Z".parse().unwrap();
        let f = find(
            &http,
            &FlightsConfig::default(),
            &dl300(),
            now,
            &Days::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(f.source, Source::FlightStats);
        assert_eq!(f.route(), "Salt Lake City SLC → Paris CDG");
        assert_eq!(f.status(), ("In volo – In orario".to_owned(), Tone::Good));
        let (left, estimated) = f.remaining(now).unwrap();
        assert!(!estimated);
        assert_eq!(format_duration(left.as_secs()), "7 h 35 min");
        assert!(f.aircraft(now).is_some());
        assert_eq!(
            http.calls.lock().unwrap().as_slice(),
            ["https://www.flightstats.com/v2/flight-tracker/DL/300"]
        );
        let Lookup::Ready(_) = service.fetch(&http, &FlightsConfig::default(), &dl300()) else {
            panic!("no flight");
        };
        assert!(!service.lookup(&dl300()).1);
    }

    #[test]
    fn day_page_remembered() {
        let http = http(NOBODY, None, Some(flightstats::tests::DL300_EN_ROUTE));
        let days = Days::default();
        let config = FlightsConfig::default();
        // The next evening, the page of the current day is asked first,
        // then the closer flight's.
        let now: Timestamp = "2026-12-14T22:00:00Z".parse().unwrap();
        find(&http, &config, &dl300(), now, &days).unwrap().unwrap();
        let first: Vec<String> = http.calls.lock().unwrap().drain(..).collect();
        assert_eq!(first.len(), 2);
        assert!(first[1].contains("date=14"));
        // A refresh asks that day's page directly.
        find(&http, &config, &dl300(), now, &days).unwrap().unwrap();
        assert_eq!(http.calls.lock().unwrap()[0], first[1]);
    }

    #[test]
    fn warm_up_throttled() {
        let service = FlightService::default();
        let http = http(NOBODY, None, None);
        service.warm_up(&http, &FlightsConfig::default());
        service.warm_up(&http, &FlightsConfig::default());
        assert_eq!(
            http.calls.lock().unwrap().as_slice(),
            ["HEAD https://www.flightstats.com/v2/"]
        );
        let off = FlightsConfig {
            flightstats: false,
            ..FlightsConfig::default()
        };
        FlightService::default().warm_up(&http, &off);
        assert_eq!(http.calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn live_position_only() {
        let _it = scoped(Lang::It);
        // FlightStats does not know it (or is off): the aircraft alone.
        let fake = http(DAL300_ADSBFI, None, None);
        let f = find(
            &fake,
            &FlightsConfig::default(),
            &dl300(),
            Timestamp::now(),
            &Days::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(f.source, Source::Free);
        assert!(!f.route_known);
        assert_eq!(f.route(), "Rotta sconosciuta");
        assert_eq!(f.phase, Phase::EnRoute);
        assert!(f.remaining(Timestamp::now()).is_none());
        let (at, course) = f.aircraft(Timestamp::now()).unwrap();
        assert!((at.lat - 48.14).abs() < 0.01 && (course - 40.37).abs() < 0.01);
        assert!(fake.calls.lock().unwrap()[1].ends_with("/callsign/DAL300"));
        let off = FlightsConfig {
            flightstats: false,
            ..FlightsConfig::default()
        };
        let fake = http(
            DAL300_ADSBFI,
            None,
            Some(flightstats::tests::DL300_EN_ROUTE),
        );
        let f = find(&fake, &off, &dl300(), Timestamp::now(), &Days::default())
            .unwrap()
            .unwrap();
        assert_eq!(f.source, Source::Free);
    }

    #[test]
    fn unknown_flights() {
        let service = FlightService::default();
        let http = http(NOBODY, None, None);
        assert_eq!(
            service.fetch(&http, &FlightsConfig::default(), &ba251()),
            Lookup::NotFound
        );
        // FlightStats, then adsb.fi.
        assert_eq!(http.calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn keyed_data() {
        let _it = scoped(Lang::It);
        let http = http(NOBODY, Some(sources::tests::AERODATABOX), None);
        let now: Timestamp = "2026-12-13T00:10:00Z".parse().unwrap();
        let f = find(&http, &keyed(), &ba251(), now, &Days::default())
            .unwrap()
            .unwrap();
        assert_eq!(f.source, Source::AeroDataBox);
        assert_eq!(f.origin.gate.as_deref(), Some("C54"));
        assert_eq!(f.status(), ("In volo – In orario".to_owned(), Tone::Good));
        let (left, estimated) = f.remaining(now).unwrap();
        assert!(!estimated);
        assert_eq!(format_duration(left.as_secs()), "12 h 24 min");
        let today = jiff::civil::date(2026, 12, 13);
        assert_eq!(
            format_moment(f.destination.time().unwrap(), today),
            "Oggi 09:34"
        );
        assert_eq!(format_moment(f.origin.time().unwrap(), today), "Ieri 22:31");
    }

    #[test]
    fn keyed_falls_back_to_flightstats() {
        let http = http(NOBODY, None, Some(flightstats::tests::DL300_EN_ROUTE));
        let f = find(
            &http,
            &keyed(),
            &dl300(),
            Timestamp::now(),
            &Days::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(f.source, Source::FlightStats);
    }

    #[test]
    fn delays() {
        let _it = scoped(Lang::It);
        let http = http(NOBODY, Some(sources::tests::AERODATABOX), None);
        let now: Timestamp = "2026-12-13T00:10:00Z".parse().unwrap();
        let mut f = find(&http, &keyed(), &ba251(), now, &Days::default())
            .unwrap()
            .unwrap();
        f.destination.expected = f.destination.scheduled.map(|m| Moment {
            utc: m.utc + SignedDuration::from_mins(50),
            ..m
        });
        assert_eq!(
            f.status(),
            ("In volo – In ritardo di 50 min".to_owned(), Tone::Warning)
        );
    }
}
