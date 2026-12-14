//! The public `FlightStats` flight tracker pages: status, airports, times,
//! gates, aircraft and track, from the JSON the page carries
//! (`__NEXT_DATA__`). On by default (`[flights] flightstats`), for the
//! user's personal use: their terms do not allow automated access, so it
//! must not be enabled in a public release.
//!
//! The page without a date shows the flight of the current UTC day; a
//! flight in the air since yesterday is found through the list of other
//! days on the same page ([`Page::closest`]).

use jiff::Timestamp;
use jiff::civil::DateTime;
use serde::Deserialize;

use super::geo::LatLon;
use super::{Endpoint, FlightCode, Live, Moment, Phase, Plane, airports};
use crate::error::{Error, Result};

const BASE: &str = "https://www.flightstats.com/v2";
/// Asked (`HEAD`) to open the connection ahead of a lookup.
pub(super) const HOME: &str = "https://www.flightstats.com/v2/";
const KMH_PER_MPH: f64 = 1.609_344;

/// Sent with each request: the pages are made for browsers.
pub(super) const HEADERS: &[(&str, &str)] = &[
    (
        "User-Agent",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36",
    ),
    ("Accept", "text/html"),
];

/// The tracker page of `code` for the current day.
pub(super) fn url(code: &FlightCode) -> String {
    format!(
        "{BASE}/flight-tracker/{}/{}",
        code.airline.iata, code.number
    )
}

/// A flight as the page shows it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Status {
    pub number: String,
    pub airline: Option<String>,
    pub phase: Phase,
    pub origin: Endpoint,
    pub destination: Endpoint,
    pub live: Option<Live>,
    /// Oldest first.
    pub flown: Vec<LatLon>,
    pub plane: Option<Plane>,
}

/// What one page holds.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Page {
    pub flight: Option<Status>,
    flight_id: Option<u64>,
    /// Scheduled departure of the page's flight and its length.
    span: Option<(Timestamp, Timestamp)>,
    /// The flights of the days around, by scheduled departure.
    days: Vec<(Timestamp, String)>,
}

impl Page {
    /// The page of the flight that matters now, when it is not this one:
    /// the flight in the air, else the one whose span is closest to now
    /// (all flights of a number are taken to last as long as this one).
    pub fn closest(&self, now: Timestamp) -> Option<String> {
        let length = self.span.map_or(jiff::SignedDuration::ZERO, |(dep, arr)| {
            arr.duration_since(dep)
        });
        let distance = |dep: Timestamp| {
            let arr = dep + length;
            if now < dep {
                dep.duration_since(now)
            } else if now > arr {
                now.duration_since(arr)
            } else {
                jiff::SignedDuration::ZERO
            }
        };
        let (_, url) = self.days.iter().min_by_key(|(dep, _)| distance(*dep))?;
        let same = self
            .flight_id
            .is_some_and(|id| url.contains(&format!("flightId={id}")));
        (!same).then(|| format!("{BASE}{url}"))
    }
}

#[derive(Deserialize)]
struct NextData {
    props: Props,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Props {
    initial_state: InitialState,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitialState {
    flight_tracker: Option<Tracker>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tracker {
    flight: Option<FsFlight>,
    #[serde(default)]
    other_days: Vec<FsDay>,
}

#[derive(Deserialize)]
struct FsDay {
    #[serde(default)]
    flights: Vec<FsDayFlight>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsDayFlight {
    url: String,
    sort_time: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsFlight {
    flight_id: Option<u64>,
    schedule: FsSchedule,
    status: FsStatus,
    result_header: Option<FsHeader>,
    departure_airport: FsAirport,
    arrival_airport: FsAirport,
    diverted_airport: Option<FsAirport>,
    additional_flight_info: Option<FsInfo>,
    positional: Option<FsPositional>,
}

#[derive(Deserialize)]
struct FsSchedule {
    #[serde(rename = "scheduledDeparture")]
    dep_local: Option<String>,
    #[serde(rename = "scheduledDepartureUTC")]
    dep_utc: Option<String>,
    #[serde(rename = "estimatedActualDeparture")]
    dep_expected_local: Option<String>,
    #[serde(rename = "estimatedActualDepartureUTC")]
    dep_expected_utc: Option<String>,
    #[serde(rename = "scheduledArrival")]
    arr_local: Option<String>,
    #[serde(rename = "scheduledArrivalUTC")]
    arr_utc: Option<String>,
    #[serde(rename = "estimatedActualArrival")]
    arr_expected_local: Option<String>,
    #[serde(rename = "estimatedActualArrivalUTC")]
    arr_expected_utc: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsStatus {
    status_code: String,
    #[serde(default)]
    diverted: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsHeader {
    carrier: Option<FsCarrier>,
    flight_number: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsCarrier {
    name: String,
    fs: Option<String>,
}

#[derive(Deserialize)]
struct FsAirport {
    iata: Option<String>,
    fs: Option<String>,
    name: String,
    city: Option<String>,
    gate: Option<String>,
    terminal: Option<String>,
}

#[derive(Deserialize)]
struct FsInfo {
    equipment: Option<FsEquipment>,
}

#[derive(Deserialize)]
struct FsEquipment {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsPositional {
    flex_track: Option<FsTrack>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsTrack {
    tail_number: Option<String>,
    #[serde(default)]
    positions: Vec<FsPosition>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FsPosition {
    lat: f64,
    lon: f64,
    speed_mph: Option<f64>,
    altitude_ft: Option<f64>,
    course: Option<f64>,
}

fn moment(local: Option<&String>, utc: Option<&String>) -> Option<Moment> {
    Some(Moment {
        utc: utc?.parse().ok()?,
        local: local?.parse::<DateTime>().ok()?,
    })
}

impl FsAirport {
    fn endpoint(self, scheduled: Option<Moment>, expected: Option<Moment>) -> Endpoint {
        let code = self.iata.or(self.fs).unwrap_or_default();
        let location = airports::location(&code);
        Endpoint {
            city: self.city.unwrap_or_else(|| self.name.clone()),
            name: self.name,
            location,
            terminal: self.terminal,
            gate: self.gate,
            scheduled,
            expected,
            code,
        }
    }
}

fn phase_of(status: &FsStatus) -> Phase {
    if status.diverted {
        return Phase::Diverted;
    }
    match status.status_code.as_str() {
        "S" => Phase::Scheduled,
        "A" => Phase::EnRoute,
        "L" => Phase::Landed,
        "C" => Phase::Cancelled,
        "D" | "R" => Phase::Diverted,
        _ => Phase::Unknown,
    }
}

/// The JSON object assigned to `__NEXT_DATA__` in the page.
fn next_data(html: &[u8]) -> Result<NextData> {
    const MARK: &[u8] = b"__NEXT_DATA__ = ";
    let start = html
        .windows(MARK.len())
        .position(|w| w == MARK)
        .ok_or_else(|| Error::Platform("FlightStats page without flight data".into()))?;
    let mut values =
        serde_json::Deserializer::from_slice(&html[start + MARK.len()..]).into_iter::<NextData>();
    values
        .next()
        .ok_or_else(|| Error::Platform("FlightStats page without flight data".into()))?
        .map_err(|err| Error::Platform(format!("unexpected FlightStats data: {err}")))
}

/// Reads a tracker page.
pub(super) fn parse(html: &[u8]) -> Result<Page> {
    let Some(tracker) = next_data(html)?.props.initial_state.flight_tracker else {
        return Ok(Page {
            flight: None,
            flight_id: None,
            span: None,
            days: Vec::new(),
        });
    };
    let days = tracker
        .other_days
        .into_iter()
        .flat_map(|d| d.flights)
        .filter_map(|f| Some((f.sort_time.parse().ok()?, f.url)))
        .collect();
    let Some(f) = tracker.flight else {
        return Ok(Page {
            flight: None,
            flight_id: None,
            span: None,
            days,
        });
    };
    let s = &f.schedule;
    let dep = moment(s.dep_local.as_ref(), s.dep_utc.as_ref());
    let dep_expected = moment(s.dep_expected_local.as_ref(), s.dep_expected_utc.as_ref());
    let arr = moment(s.arr_local.as_ref(), s.arr_utc.as_ref());
    let arr_expected = moment(s.arr_expected_local.as_ref(), s.arr_expected_utc.as_ref());
    let span = dep.zip(arr).map(|(d, a)| (d.utc, a.utc));
    let phase = phase_of(&f.status);
    let track = f.positional.and_then(|p| p.flex_track);
    // Positions come newest first.
    let positions = track.as_ref().map_or(&[][..], |t| &t.positions[..]);
    let live = positions
        .first()
        .filter(|_| phase.is_flying())
        .map(|p| Live {
            position: LatLon::new(p.lat, p.lon),
            track: p.course,
            altitude_ft: p.altitude_ft,
            speed_kmh: p.speed_mph.map(|v| v * KMH_PER_MPH),
            on_ground: false,
        });
    let flown = positions
        .iter()
        .rev()
        .map(|p| LatLon::new(p.lat, p.lon))
        .collect();
    let model = f
        .additional_flight_info
        .and_then(|i| i.equipment)
        .and_then(|e| e.name);
    let registration = track.and_then(|t| t.tail_number);
    let plane = (model.is_some() || registration.is_some()).then_some(Plane {
        model,
        registration,
    });
    let header = f.result_header;
    let carrier = header.as_ref().and_then(|h| h.carrier.as_ref());
    let number = format!(
        "{}{}",
        carrier.and_then(|c| c.fs.clone()).unwrap_or_default(),
        header
            .as_ref()
            .and_then(|h| h.flight_number.clone())
            .unwrap_or_default()
    );
    // A diverted flight ends where it landed.
    let arrival = match f.diverted_airport {
        Some(diverted) if phase == Phase::Diverted => diverted,
        _ => f.arrival_airport,
    };
    Ok(Page {
        flight_id: f.flight_id,
        span,
        days,
        flight: Some(Status {
            number,
            airline: carrier.map(|c| c.name.clone()),
            phase,
            origin: f.departure_airport.endpoint(dep, dep_expected),
            destination: arrival.endpoint(arr, arr_expected),
            live,
            flown,
            plane,
        }),
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// DL300 on 2026-12-13, in the air over Canada (positions trimmed).
    pub const DL300_EN_ROUTE: &str = include_str!("testdata/flightstats_dl300.html");

    #[test]
    fn en_route_page() {
        let page = parse(DL300_EN_ROUTE.as_bytes()).unwrap();
        let f = page.flight.clone().unwrap();
        assert_eq!(f.number, "DL300");
        assert_eq!(f.airline.as_deref(), Some("Delta Air Lines"));
        assert_eq!(f.phase, Phase::EnRoute);
        assert_eq!(
            (f.origin.code.as_str(), f.destination.code.as_str()),
            ("SLC", "CDG")
        );
        assert_eq!(f.origin.gate.as_deref(), Some("A19"));
        assert_eq!(f.destination.terminal.as_deref(), Some("2E"));
        assert!(f.destination.location.is_some());
        let arrival = f.destination.time().unwrap();
        assert_eq!(
            arrival.utc,
            "2026-12-14T08:55:00Z".parse::<Timestamp>().unwrap()
        );
        assert_eq!(arrival.local.hour(), 9);
        assert_eq!(f.destination.delay_minutes(), Some(-5));
        let live = f.live.unwrap();
        assert!((live.position.lat - 49.818_055).abs() < 1e-6);
        assert_eq!(live.track, Some(57.0));
        assert_eq!(f.flown.len(), 2);
        assert!((f.flown[1].lat - 49.818_055).abs() < 1e-6, "oldest first");
        let plane = f.plane.unwrap();
        assert_eq!(plane.model.as_deref(), Some("Airbus A330-300"));
        assert_eq!(plane.registration.as_deref(), Some("N820NW"));
        // Already the flight in the air.
        let now: Timestamp = "2026-12-14T01:20:00Z".parse().unwrap();
        assert_eq!(page.closest(now), None);
    }

    #[test]
    fn closest_day() {
        let page = parse(DL300_EN_ROUTE.as_bytes()).unwrap();
        // The next day's flight is closest the day after.
        let now: Timestamp = "2026-12-14T22:00:00Z".parse().unwrap();
        let url = page.closest(now).unwrap();
        assert!(url.starts_with("https://www.flightstats.com/v2/flight-tracker/DL/300?"));
        assert!(url.contains("date=14"), "{url}");
    }

    #[test]
    fn not_a_tracker_page() {
        assert!(parse(b"<html>blocked</html>").is_err());
        let empty = br#"<script>__NEXT_DATA__ = {"props":{"initialState":{"flightTracker":{"flight":null,"otherDays":[]}}}};__NEXT_LOADED_PAGES__=[]</script>"#;
        assert_eq!(parse(empty).unwrap().flight, None);
    }
}
