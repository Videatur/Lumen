//! Flight status, shown like macOS Spotlight (`BA251`, `volo AZ610`): a
//! row with the airline and route, and a side panel with a map, status,
//! airports, terminals, gates and times.
//!
//! Only a known flight number is looked up (see [`parse_query`]); a code
//! typed in lower case (`ba251`) only when its row is selected. Without
//! configuration the data is free and needs no key: the route from
//! `adsbdb.com` and the live position from `adsb.fi` (personal,
//! non-commercial use, credited in the panel). With the user's own
//! `AeroDataBox` key (`[flights] aerodatabox_key`), status, terminals,
//! gates and times are added. Airline codes are from `OpenFlights` (`ODbL`);
//! the map is Natural Earth (public domain).
//!
//! Requests are made by the UI on a background thread through
//! [`FlightService::fetch`]; the synchronous provider only reads the
//! in-memory cache.

mod code;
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
/// Within this distance of an airport, an aircraft on the ground is there.
const AT_AIRPORT_KM: f64 = 15.0;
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

    fn is_over(self) -> bool {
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

/// Where the data came from, credited in the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `adsbdb.com` and `adsb.fi`.
    Free,
    AeroDataBox,
}

impl Source {
    /// The credit line shown under the panel.
    pub fn credit(self) -> &'static str {
        match self {
            Self::Free => "adsbdb.com · adsb.fi",
            Self::AeroDataBox => "AeroDataBox",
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
    pub source: Source,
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
        let (from, to) = (self.origin.location?, self.destination.location?);
        if let Some(live) = self.live.filter(|_| !self.phase.is_over()) {
            let course = live
                .track
                .unwrap_or_else(|| geo::bearing(live.position, to));
            return Some((live.position, course));
        }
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

    /// "Londra LHR → Santiago SCL".
    pub fn route(&self) -> String {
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
pub struct FlightService(Arc<Mutex<HashMap<String, (Instant, Entry)>>>);

impl FlightService {
    /// The cached state of `code`, and whether it must be (re)downloaded.
    pub fn lookup(&self, code: &FlightCode) -> (Lookup, bool) {
        let cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match cache.get(&code.iata()) {
            None => (Lookup::Pending, true),
            Some((at, entry)) => {
                let age = at.elapsed();
                match entry {
                    Entry::Ready(flight) => {
                        let max_age = if flight.phase.is_over() {
                            IDLE_MAX_AGE
                        } else if flight.source == Source::AeroDataBox {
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

    /// Downloads the status of `code` and caches the outcome. Blocks: call
    /// it on a background thread.
    pub fn fetch(
        &self,
        http: &dyn HttpClient,
        config: &FlightsConfig,
        code: &FlightCode,
    ) -> Lookup {
        let key = code.iata();
        let entry = match find(http, config, code, Timestamp::now()) {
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
        let mut cache = self.0.lock().unwrap_or_else(PoisonError::into_inner);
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

/// `AeroDataBox` first when a key is set (falling back to the free data
/// if it fails or does not know the flight), else the free data.
fn find(
    http: &dyn HttpClient,
    config: &FlightsConfig,
    code: &FlightCode,
    now: Timestamp,
) -> Result<Option<Flight>> {
    if !config.aerodatabox_key.trim().is_empty() {
        match find_keyed(http, config, code, now) {
            Ok(Some(flight)) => return Ok(Some(flight)),
            Ok(None) => log::info!("AeroDataBox does not know {}", code.iata()),
            Err(err) => log::warn!("AeroDataBox for {}: {err}", code.iata()),
        }
    }
    find_free(http, code)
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
        source: Source::AeroDataBox,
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

fn find_free(http: &dyn HttpClient, code: &FlightCode) -> Result<Option<Flight>> {
    let body = match http.get(&sources::adsbdb_url(&code.iata())) {
        Ok(body) => body,
        Err(err) if is_not_found(&err) => {
            // Some routes are only known by the ICAO call sign.
            match code.icao() {
                Some(icao) => match http.get(&sources::adsbdb_url(&icao)) {
                    Ok(body) => body,
                    Err(err) if is_not_found(&err) => return Ok(None),
                    Err(err) => return Err(err),
                },
                None => return Ok(None),
            }
        }
        Err(err) => return Err(err),
    };
    let Some(route) = sources::parse_adsbdb(&body)? else {
        return Ok(None);
    };
    let callsign = route.callsign_icao.clone().or_else(|| code.icao());
    let live = match &callsign {
        Some(callsign) => match http.get(&sources::adsbfi_url(callsign)) {
            Ok(body) => sources::parse_adsbfi(&body).unwrap_or_else(|err| {
                log::warn!("adsb.fi for {callsign}: {err}");
                None
            }),
            Err(err) => {
                log::warn!("adsb.fi for {callsign}: {err}");
                None
            }
        },
        None => None,
    };
    let near = |point: Option<LatLon>, live: &Live| {
        point.is_some_and(|p| geo::distance_km(p, live.position) < AT_AIRPORT_KM)
    };
    let phase = match &live {
        None => Phase::NoLiveData,
        Some(l) if l.on_ground && near(route.destination.location, l) => Phase::Landed,
        Some(l) if l.on_ground => Phase::OnGround,
        Some(_) => Phase::EnRoute,
    };
    Ok(Some(Flight {
        number: route.callsign_iata.unwrap_or_else(|| code.iata()),
        airline: route
            .airline
            .unwrap_or_else(|| code.airline.name.to_owned()),
        origin: route.origin,
        destination: route.destination,
        phase,
        live,
        source: Source::Free,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    struct FakeHttp {
        adsbdb: Option<&'static str>,
        adsbfi: &'static str,
        aerodatabox: Option<&'static str>,
        calls: Mutex<Vec<String>>,
    }

    impl HttpClient for FakeHttp {
        fn get(&self, url: &str) -> Result<Vec<u8>> {
            self.calls.lock().unwrap().push(url.to_owned());
            let not_found = || Error::Http {
                status: 404,
                url: url.to_owned(),
            };
            if url.contains("adsbdb") {
                self.adsbdb
                    .map(|b| b.as_bytes().to_vec())
                    .ok_or_else(not_found)
            } else if url.contains("adsb.fi") {
                Ok(self.adsbfi.as_bytes().to_vec())
            } else {
                Err(Error::Platform("offline".into()))
            }
        }

        fn get_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>> {
            if headers.is_empty() {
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
    }

    fn http(adsbdb: Option<&'static str>, aerodatabox: Option<&'static str>) -> FakeHttp {
        FakeHttp {
            adsbdb,
            adsbfi: sources::tests::ADSBFI,
            aerodatabox,
            calls: Mutex::default(),
        }
    }

    fn ba251() -> FlightCode {
        let _en = scoped(Lang::En);
        parse_query("BA251").unwrap()
    }

    fn keyed() -> FlightsConfig {
        FlightsConfig {
            aerodatabox_key: "secret".into(),
            ..FlightsConfig::default()
        }
    }

    #[test]
    fn free_data() {
        let _it = scoped(Lang::It);
        let service = FlightService::default();
        assert_eq!(service.lookup(&ba251()), (Lookup::Pending, true));
        let http = http(Some(sources::tests::ADSBDB), None);
        let Lookup::Ready(f) = service.fetch(&http, &FlightsConfig::default(), &ba251()) else {
            panic!("no flight");
        };
        assert_eq!(f.source, Source::Free);
        assert_eq!(f.airline, "British Airways");
        assert_eq!(f.route(), "London LHR → Santiago SCL");
        assert_eq!(f.phase, Phase::EnRoute);
        assert_eq!(f.status(), ("In volo".to_owned(), Tone::Good));
        let (left, estimated) = f.remaining(Timestamp::now()).unwrap();
        assert!(estimated);
        assert!((5..9).contains(&(left.as_secs() / 3600)), "{left:?}");
        assert!(f.aircraft(Timestamp::now()).is_some());
        let calls = http.calls.lock().unwrap();
        assert!(calls[0].ends_with("/callsign/BA251"));
        assert!(calls[1].ends_with("/callsign/BAW251"));
        assert!(!service.lookup(&ba251()).1);
    }

    #[test]
    fn unknown_flights() {
        let service = FlightService::default();
        let http = http(None, None);
        assert_eq!(
            service.fetch(&http, &FlightsConfig::default(), &ba251()),
            Lookup::NotFound
        );
        // Tried with the IATA and then the ICAO number.
        assert_eq!(http.calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn keyed_data() {
        let _it = scoped(Lang::It);
        let http = http(None, Some(sources::tests::AERODATABOX));
        let now: Timestamp = "2026-12-13T00:10:00Z".parse().unwrap();
        let f = find(&http, &keyed(), &ba251(), now).unwrap().unwrap();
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
    fn keyed_falls_back_to_free() {
        let http = http(Some(sources::tests::ADSBDB), None);
        let f = find(&http, &keyed(), &ba251(), Timestamp::now())
            .unwrap()
            .unwrap();
        assert_eq!(f.source, Source::Free);
    }

    #[test]
    fn delays() {
        let _it = scoped(Lang::It);
        let http = http(None, Some(sources::tests::AERODATABOX));
        let now: Timestamp = "2026-12-13T00:10:00Z".parse().unwrap();
        let mut f = find(&http, &keyed(), &ba251(), now).unwrap().unwrap();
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
