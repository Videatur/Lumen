//! The online sources of flight data and their answers.
//!
//! - `adsbdb.com`: the route of a flight number (airline, origin and
//!   destination airports), free, no key.
//! - `adsb.fi` open data: the live position of an aircraft by call sign,
//!   free for personal, non-commercial use, 1 request per second.
//! - `AeroDataBox` (optional, with the user's own key from API.market or
//!   RapidAPI): status, terminals, gates and times.

use jiff::Timestamp;
use jiff::civil::DateTime;
use serde::Deserialize;

use super::geo::LatLon;
use super::{Endpoint, Live, Moment, Phase};
use crate::config::{AeroDataBoxService, FlightsConfig};
use crate::error::{Error, Result};

const KMH_PER_KNOT: f64 = 1.852;

// ---------------------------------------------------------------- adsbdb

pub(super) fn adsbdb_url(code: &str) -> String {
    format!("https://api.adsbdb.com/v0/callsign/{code}")
}

/// The route found by `adsbdb`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Route {
    pub callsign_icao: Option<String>,
    pub callsign_iata: Option<String>,
    pub airline: Option<String>,
    pub origin: Endpoint,
    pub destination: Endpoint,
}

#[derive(Deserialize)]
struct AdsbdbAnswer {
    response: AdsbdbResponse,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AdsbdbResponse {
    Found {
        flightroute: Box<AdsbdbRoute>,
    },
    /// `"unknown callsign"`.
    Other(#[allow(dead_code, reason = "only tells the flight is unknown")] serde_json::Value),
}

#[derive(Deserialize)]
struct AdsbdbRoute {
    callsign_icao: Option<String>,
    callsign_iata: Option<String>,
    airline: Option<AdsbdbAirline>,
    origin: AdsbdbAirport,
    destination: AdsbdbAirport,
}

#[derive(Deserialize)]
struct AdsbdbAirline {
    name: String,
}

#[derive(Deserialize)]
struct AdsbdbAirport {
    name: String,
    municipality: Option<String>,
    iata_code: Option<String>,
    icao_code: Option<String>,
    latitude: f64,
    longitude: f64,
}

impl From<AdsbdbAirport> for Endpoint {
    fn from(a: AdsbdbAirport) -> Self {
        Self {
            code: a.iata_code.or(a.icao_code).unwrap_or_default(),
            city: a.municipality.unwrap_or_else(|| a.name.clone()),
            name: a.name,
            location: Some(LatLon::new(a.latitude, a.longitude)),
            ..Self::default()
        }
    }
}

/// `None` when the flight number is unknown.
pub(super) fn parse_adsbdb(body: &[u8]) -> Result<Option<Route>> {
    let answer: AdsbdbAnswer = serde_json::from_slice(body).map_err(json_error)?;
    Ok(match answer.response {
        AdsbdbResponse::Found { flightroute: r } => Some(Route {
            callsign_icao: r.callsign_icao,
            callsign_iata: r.callsign_iata,
            airline: r.airline.map(|a| a.name),
            origin: r.origin.into(),
            destination: r.destination.into(),
        }),
        AdsbdbResponse::Other(_) => None,
    })
}

// ---------------------------------------------------------------- adsb.fi

pub(super) fn adsbfi_url(callsign: &str) -> String {
    format!("https://opendata.adsb.fi/api/v2/callsign/{callsign}")
}

#[derive(Deserialize)]
struct AdsbfiAnswer {
    #[serde(default)]
    ac: Vec<AdsbfiAircraft>,
}

#[derive(Deserialize)]
struct AdsbfiAircraft {
    lat: Option<f64>,
    lon: Option<f64>,
    /// Feet, or `"ground"`.
    alt_baro: Option<serde_json::Value>,
    /// Knots.
    gs: Option<f64>,
    track: Option<f64>,
    /// Seconds since the position was received.
    seen_pos: Option<f64>,
}

/// Positions older than this are ignored (the aircraft left coverage).
const MAX_POSITION_AGE_S: f64 = 300.0;

/// The most recent position, if the aircraft is being received.
pub(super) fn parse_adsbfi(body: &[u8]) -> Result<Option<Live>> {
    let answer: AdsbfiAnswer = serde_json::from_slice(body).map_err(json_error)?;
    Ok(answer
        .ac
        .into_iter()
        .filter(|a| a.seen_pos.unwrap_or(0.0) <= MAX_POSITION_AGE_S)
        .filter_map(|a| {
            let position = LatLon::new(a.lat?, a.lon?);
            let on_ground =
                matches!(&a.alt_baro, Some(serde_json::Value::String(s)) if s == "ground");
            Some((
                a.seen_pos.unwrap_or(0.0),
                Live {
                    position,
                    track: a.track,
                    altitude_ft: a.alt_baro.as_ref().and_then(serde_json::Value::as_f64),
                    speed_kmh: a.gs.map(|kt| kt * KMH_PER_KNOT),
                    on_ground,
                },
            ))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, live)| live))
}

// ---------------------------------------------------------------- AeroDataBox

/// URL and headers of the status request for `code` ("BA251").
pub(super) fn aerodatabox_request(
    config: &FlightsConfig,
    code: &str,
) -> (String, Vec<(&'static str, String)>) {
    let key = config.aerodatabox_key.trim().to_owned();
    match config.aerodatabox_service {
        AeroDataBoxService::ApiMarket => (
            format!(
                "https://prod.api.market/api/v1/aedbx/aerodatabox/flights/Number/{code}?withLocation=true&withAircraftImage=false"
            ),
            vec![("x-api-market-key", key)],
        ),
        AeroDataBoxService::RapidApi => (
            format!(
                "https://aerodatabox.p.rapidapi.com/flights/number/{code}?withLocation=true&withAircraftImage=false"
            ),
            vec![
                ("X-RapidAPI-Key", key),
                ("X-RapidAPI-Host", "aerodatabox.p.rapidapi.com".to_owned()),
            ],
        ),
    }
}

/// One flight of the `AeroDataBox` answer, already converted.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Status {
    pub number: String,
    pub callsign: Option<String>,
    pub airline: Option<String>,
    pub phase: Phase,
    pub origin: Endpoint,
    pub destination: Endpoint,
    pub live: Option<Live>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdbFlight {
    number: String,
    call_sign: Option<String>,
    status: String,
    departure: AdbMovement,
    arrival: AdbMovement,
    airline: Option<AdbAirline>,
    location: Option<AdbLocation>,
}

#[derive(Deserialize)]
struct AdbAirline {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdbMovement {
    airport: AdbAirport,
    scheduled_time: Option<AdbTime>,
    revised_time: Option<AdbTime>,
    predicted_time: Option<AdbTime>,
    runway_time: Option<AdbTime>,
    terminal: Option<String>,
    gate: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdbAirport {
    name: String,
    iata: Option<String>,
    icao: Option<String>,
    short_name: Option<String>,
    municipality_name: Option<String>,
    location: Option<AdbPoint>,
}

#[derive(Deserialize)]
struct AdbPoint {
    lat: f64,
    lon: f64,
}

#[derive(Deserialize)]
struct AdbTime {
    utc: String,
    local: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdbLocation {
    lat: f64,
    lon: f64,
    altitude: Option<AdbFeet>,
    ground_speed: Option<AdbSpeed>,
    true_track: Option<AdbDegrees>,
}

#[derive(Deserialize)]
struct AdbFeet {
    feet: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdbSpeed {
    km_per_hour: f64,
}

#[derive(Deserialize)]
struct AdbDegrees {
    deg: f64,
}

/// "2026-12-13 08:40Z" and "2026-12-13 09:40+01:00".
fn parse_moment(time: &AdbTime) -> Option<Moment> {
    let iso = |s: &str| s.trim().replacen(' ', "T", 1);
    let utc: Timestamp = iso(&time.utc).parse().ok()?;
    let local = iso(&time.local);
    // The civil part: everything before the offset.
    let civil = local.get(..16).and_then(|s| s.parse::<DateTime>().ok())?;
    Some(Moment { utc, local: civil })
}

fn phase_of(status: &str) -> Phase {
    match status {
        "Expected" | "Delayed" => Phase::Scheduled,
        "CheckIn" => Phase::CheckIn,
        "Boarding" => Phase::Boarding,
        "GateClosed" => Phase::GateClosed,
        "Departed" => Phase::Departed,
        "EnRoute" => Phase::EnRoute,
        "Approaching" => Phase::Approaching,
        "Arrived" => Phase::Landed,
        "Canceled" | "CanceledUncertain" => Phase::Cancelled,
        "Diverted" => Phase::Diverted,
        _ => Phase::Unknown,
    }
}

impl From<AdbMovement> for Endpoint {
    fn from(m: AdbMovement) -> Self {
        let a = m.airport;
        let actual = m.runway_time.as_ref().and_then(parse_moment);
        let expected = actual.or_else(|| {
            m.revised_time
                .as_ref()
                .or(m.predicted_time.as_ref())
                .and_then(parse_moment)
        });
        Self {
            code: a.iata.or(a.icao).unwrap_or_default(),
            city: a
                .municipality_name
                .or(a.short_name)
                .unwrap_or_else(|| a.name.clone()),
            name: a.name,
            location: a.location.map(|p| LatLon::new(p.lat, p.lon)),
            terminal: m.terminal.filter(|t| !t.trim().is_empty()),
            gate: m.gate.filter(|g| !g.trim().is_empty()),
            scheduled: m.scheduled_time.as_ref().and_then(parse_moment),
            expected,
        }
    }
}

/// Every flight with that number around today (usually yesterday's,
/// today's and tomorrow's). An empty answer means none.
pub(super) fn parse_aerodatabox(body: &[u8]) -> Result<Vec<Status>> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Vec::new());
    }
    let flights: Vec<AdbFlight> = serde_json::from_slice(body).map_err(json_error)?;
    Ok(flights
        .into_iter()
        .map(|f| Status {
            number: f.number.replace(' ', ""),
            callsign: f.call_sign,
            airline: f.airline.map(|a| a.name),
            phase: phase_of(&f.status),
            origin: f.departure.into(),
            destination: f.arrival.into(),
            live: f.location.map(|l| Live {
                position: LatLon::new(l.lat, l.lon),
                track: l.true_track.map(|t| t.deg),
                altitude_ft: l.altitude.map(|a| a.feet),
                speed_kmh: l.ground_speed.map(|s| s.km_per_hour),
                on_ground: false,
            }),
        })
        .collect())
}

#[allow(clippy::needless_pass_by_value, reason = "used as a map_err function")]
fn json_error(err: serde_json::Error) -> Error {
    Error::Platform(format!("unexpected flight data: {err}"))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub const ADSBDB: &str = r#"{"response":{"flightroute":{"callsign":"BAW251","callsign_icao":"BAW251","callsign_iata":"BA251","airline":{"name":"British Airways","icao":"BAW","iata":"BA","country":"United Kingdom","country_iso":"GB","callsign":"SPEEDBIRD"},"origin":{"country_iso_name":"GB","country_name":"United Kingdom","elevation":83,"iata_code":"LHR","icao_code":"EGLL","latitude":51.4706,"longitude":-0.461941,"municipality":"London","name":"London Heathrow Airport"},"destination":{"country_iso_name":"CL","country_name":"Chile","elevation":1555,"iata_code":"SCL","icao_code":"SCEL","latitude":-33.393001556396484,"longitude":-70.78579711914062,"municipality":"Santiago","name":"Comodoro Arturo Merino Benítez International Airport"}}}}"#;

    pub const ADSBFI: &str = r#"{"ac":[{"hex":"406b8a","flight":"BAW251  ","lat":20.5,"lon":-28.25,"alt_baro":38000,"gs":490.5,"track":211.3,"seen_pos":2.1},{"hex":"406b8b","flight":"BAW251  ","lat":51.47,"lon":-0.46,"alt_baro":"ground","seen_pos":900.0}],"msg":"No error","now":1797120000000,"total":2}"#;

    pub const AERODATABOX: &str = r#"[{"greatCircleDistance":{"km":11650.0},"departure":{"airport":{"icao":"EGLL","iata":"LHR","name":"London Heathrow","shortName":"Heathrow","municipalityName":"London","location":{"lat":51.4706,"lon":-0.461941},"countryCode":"GB","timeZone":"Europe/London"},"scheduledTime":{"utc":"2026-12-12 22:00Z","local":"2026-12-12 22:00+00:00"},"revisedTime":{"utc":"2026-12-12 22:09Z","local":"2026-12-12 22:09+00:00"},"runwayTime":{"utc":"2026-12-12 22:31Z","local":"2026-12-12 22:31+00:00"},"terminal":"5","gate":"C54","quality":["Basic","Live"]},"arrival":{"airport":{"icao":"SCEL","iata":"SCL","name":"Santiago Arturo Merino Benítez","shortName":"Arturo Merino Benítez","municipalityName":"Santiago","location":{"lat":-33.393,"lon":-70.7858},"countryCode":"CL","timeZone":"America/Santiago"},"scheduledTime":{"utc":"2026-12-13 12:40Z","local":"2026-12-13 09:40-03:00"},"predictedTime":{"utc":"2026-12-13 12:34Z","local":"2026-12-13 09:34-03:00"},"terminal":"I","quality":["Basic"]},"lastUpdatedUtc":"2026-12-13 00:01Z","number":"BA 251","callSign":"BAW251","status":"EnRoute","codeshareStatus":"IsOperator","isCargo":false,"aircraft":{"reg":"G-STBA","model":"Boeing 777-300"},"airline":{"name":"British Airways","iata":"BA","icao":"BAW"},"location":{"pressureAltitude":{"feet":38000},"altitude":{"feet":38025},"pressure":{"hPa":206},"groundSpeed":{"kt":490,"kmPerHour":907.5},"trueTrack":{"deg":211},"reportedAtUtc":"2026-12-13 00:01Z","lat":20.5,"lon":-28.25}}]"#;

    #[test]
    fn adsbdb_route() {
        let route = parse_adsbdb(ADSBDB.as_bytes()).unwrap().unwrap();
        assert_eq!(route.callsign_icao.as_deref(), Some("BAW251"));
        assert_eq!(route.airline.as_deref(), Some("British Airways"));
        assert_eq!(route.origin.code, "LHR");
        assert_eq!(route.origin.city, "London");
        assert_eq!(route.destination.code, "SCL");
        let unknown = parse_adsbdb(br#"{"response":"unknown callsign"}"#).unwrap();
        assert_eq!(unknown, None);
    }

    #[test]
    fn adsbfi_position() {
        let live = parse_adsbfi(ADSBFI.as_bytes()).unwrap().unwrap();
        assert!((live.position.lat - 20.5).abs() < 1e-9);
        assert_eq!(live.altitude_ft, Some(38000.0));
        assert!(!live.on_ground);
        assert!((live.speed_kmh.unwrap() - 908.4).abs() < 0.1);
        assert_eq!(
            parse_adsbfi(br#"{"ac":[],"msg":"No error"}"#).unwrap(),
            None
        );
    }

    #[test]
    fn aerodatabox_status() {
        let flights = parse_aerodatabox(AERODATABOX.as_bytes()).unwrap();
        let f = &flights[0];
        assert_eq!(f.number, "BA251");
        assert_eq!(f.phase, Phase::EnRoute);
        assert_eq!(f.origin.terminal.as_deref(), Some("5"));
        assert_eq!(f.origin.gate.as_deref(), Some("C54"));
        let dep = f.origin.scheduled.unwrap();
        assert_eq!(dep.utc.to_string(), "2026-12-12T22:00:00Z");
        assert_eq!(dep.local.to_string(), "2026-12-12T22:00:00");
        // The runway time is the actual departure.
        assert_eq!(
            f.origin.expected.unwrap().local.to_string(),
            "2026-12-12T22:31:00"
        );
        assert_eq!(
            f.destination.expected.unwrap().local.to_string(),
            "2026-12-13T09:34:00"
        );
        assert_eq!(f.live.unwrap().track, Some(211.0));
        assert!(parse_aerodatabox(b"").unwrap().is_empty());
    }
}
