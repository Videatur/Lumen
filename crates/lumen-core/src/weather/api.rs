//! Open-Meteo requests and answers.
//!
//! - Geocoding: <https://open-meteo.com/en/docs/geocoding-api>
//! - Forecast: <https://open-meteo.com/en/docs>

use serde::Deserialize;

use super::{Day, Hour, Place, Weather};
use crate::error::{Error, Result};
use crate::i18n;
use crate::util::percent_encode;

/// Days in the panel, today included.
const DAYS: usize = 7;
/// Hours after the current one in the panel.
const HOURS: usize = 6;
/// Hours shown for a day other than today, spread over it.
const DAY_HOURS: [u8; 7] = [3, 6, 9, 12, 15, 18, 21];

pub(super) fn geocoding_url(place: &str) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language={}&format=json",
        percent_encode(place),
        i18n::lang().code()
    )
}

pub(super) fn forecast_url(place: &Place) -> String {
    // The service rejects coordinates with more than 4 decimals.
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}\
         &current=temperature_2m,weather_code,is_day\
         &hourly=temperature_2m,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
         &timezone=auto&forecast_days={DAYS}",
        place.latitude, place.longitude,
    )
}

fn invalid(what: impl std::fmt::Display) -> Error {
    Error::Platform(format!("unexpected weather data: {what}"))
}

#[derive(Deserialize)]
struct GeocodingAnswer {
    #[serde(default)]
    results: Vec<GeocodingResult>,
}

#[derive(Deserialize)]
struct GeocodingResult {
    name: String,
    latitude: f64,
    longitude: f64,
    admin1: Option<String>,
    country: Option<String>,
}

/// The best match, or `None` if the place is unknown.
pub(super) fn parse_geocoding(body: &[u8]) -> Result<Option<Place>> {
    let answer: GeocodingAnswer = serde_json::from_slice(body).map_err(invalid)?;
    Ok(answer.results.into_iter().next().map(|r| {
        let region = r
            .admin1
            .filter(|a| !a.eq_ignore_ascii_case(&r.name))
            .or(r.country);
        Place {
            name: match region {
                Some(region) => format!("{}, {region}", r.name),
                None => r.name,
            },
            latitude: r.latitude,
            longitude: r.longitude,
        }
    }))
}

#[derive(Deserialize)]
struct ForecastAnswer {
    current: Current,
    hourly: Hourly,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    time: String,
    temperature_2m: f64,
    weather_code: u8,
    is_day: u8,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    weather_code: Vec<Option<u8>>,
    is_day: Vec<Option<u8>>,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    weather_code: Vec<Option<u8>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_probability_max: Vec<Option<f64>>,
}

impl Hourly {
    /// The forecast of the `i`th hour, unless incomplete.
    fn hour(&self, i: usize) -> Option<Hour> {
        Some(Hour {
            hour: self.time.get(i)?.get(11..13)?.parse().ok(),
            temperature: (*self.temperature_2m.get(i)?)?,
            code: (*self.weather_code.get(i)?)?,
            is_day: self.is_day.get(i).copied().flatten().is_none_or(|d| d != 0),
        })
    }

    /// The [`DAY_HOURS`] of `date` (`2026-12-14`).
    fn of_day(&self, date: &str) -> Vec<Hour> {
        (0..self.time.len())
            .filter(|&i| self.time[i].starts_with(date))
            .filter_map(|i| self.hour(i))
            .filter(|h| h.hour.is_some_and(|h| DAY_HOURS.contains(&h)))
            .collect()
    }
}

pub(super) fn parse_forecast(body: &[u8], place: &str) -> Result<Weather> {
    let answer: ForecastAnswer = serde_json::from_slice(body).map_err(invalid)?;
    let current = answer.current;
    let mut hours = vec![Hour {
        hour: None,
        temperature: current.temperature_2m,
        code: current.weather_code,
        is_day: current.is_day != 0,
    }];
    let hourly = answer.hourly;
    // The steps start at midnight; ISO times sort as text. The current hour
    // is already shown as "now".
    let this_hour = current
        .time
        .get(..13)
        .ok_or_else(|| invalid("no current time"))?;
    hours.extend(
        (0..hourly.time.len())
            .filter(|&i| hourly.time[i].get(..13).is_some_and(|t| t > this_hour))
            .take(HOURS)
            .filter_map(|i| hourly.hour(i)),
    );
    let daily = answer.daily;
    let days: Vec<Day> = daily
        .time
        .iter()
        .enumerate()
        .filter_map(|(i, date)| {
            Some(Day {
                weekday: weekday(date)?,
                is_today: i == 0,
                code: (*daily.weather_code.get(i)?)?,
                precipitation: daily
                    .precipitation_probability_max
                    .get(i)
                    .copied()
                    .flatten()
                    .map(percent),
                max: (*daily.temperature_2m_max.get(i)?)?,
                min: (*daily.temperature_2m_min.get(i)?)?,
                hours: hourly.of_day(date),
            })
        })
        .collect();
    if days.is_empty() {
        return Err(invalid("no daily forecast"));
    }
    Ok(Weather {
        place: place.to_owned(),
        hours,
        days,
    })
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=100"
)]
fn percent(value: f64) -> u8 {
    value.round().clamp(0., 100.) as u8
}

/// Weekday of an ISO date, 0 being Sunday (`2026-12-14` → 1, Monday).
fn weekday(date: &str) -> Option<u8> {
    // Sakamoto's method.
    const OFFSETS: [i64; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut parts = date.split('-').map(str::parse::<i64>);
    let (Some(Ok(mut y)), Some(Ok(m)), Some(Ok(d))) = (parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    if !(1..=12).contains(&m) {
        return None;
    }
    if m < 3 {
        y -= 1;
    }
    let index =
        (y + y / 4 - y / 100 + y / 400 + OFFSETS[usize::try_from(m - 1).ok()?] + d).rem_euclid(7);
    u8::try_from(index).ok()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub const GEOCODING: &str = r#"{"results":[{"id":3169070,"name":"Roma","latitude":41.89193,
        "longitude":12.51133,"elevation":20.0,"feature_code":"PPLC","country_code":"IT",
        "timezone":"Europe/Rome","population":2318895,"country":"Italia","admin1":"Lazio",
        "admin2":"Roma"}],"generationtime_ms":0.9}"#;

    pub const FORECAST: &str = r#"{"latitude":41.875,"longitude":12.5,"timezone":"Europe/Rome",
        "current":{"time":"2026-12-12T13:45","interval":900,"temperature_2m":13.6,
            "weather_code":2,"is_day":1},
        "hourly":{"time":["2026-12-12T12:00","2026-12-12T13:00","2026-12-12T14:00","2026-12-12T15:00",
            "2026-12-12T16:00","2026-12-12T17:00","2026-12-12T18:00","2026-12-12T19:00",
            "2026-12-12T20:00","2026-12-13T00:00","2026-12-13T03:00","2026-12-13T04:00",
            "2026-12-13T06:00","2026-12-13T09:00","2026-12-13T12:00","2026-12-13T15:00",
            "2026-12-13T18:00","2026-12-13T21:00"],
            "temperature_2m":[12.8,13.2,13.9,13.5,12.4,null,10.1,9.6,
                9.0,8.0,7.5,7.4,7.0,9.1,12.0,11.5,null,8.2],
            "weather_code":[2,2,2,1,1,0,0,0,0,3,61,61,61,63,3,3,2,0],
            "is_day":[1,1,1,1,1,0,0,0,0,0,0,0,0,1,1,1,0,0]},
        "daily":{"time":["2026-12-12","2026-12-13","2026-12-14","2026-12-15","2026-12-16",
            "2026-12-17"],
            "weather_code":[2,61,3,0,1,80],
            "temperature_2m_max":[14.3,12.1,11.0,13.2,14.0,12.5],
            "temperature_2m_min":[6.2,7.0,5.1,3.9,4.4,6.0],
            "precipitation_probability_max":[5,80,null,0,3,45]}}"#;

    #[test]
    fn urls() {
        assert_eq!(
            {
                let _it = i18n::scoped(i18n::Lang::It);
                geocoding_url("reggio emilia")
            },
            "https://geocoding-api.open-meteo.com/v1/search?name=reggio%20emilia&count=1&language=it&format=json"
        );
        let url = forecast_url(&Place {
            name: String::new(),
            latitude: 41.891_934,
            longitude: 12.511_33,
        });
        assert!(url.contains("latitude=41.8919&longitude=12.5113&"), "{url}");
        assert!(url.ends_with("forecast_days=7"), "{url}");
    }

    #[test]
    fn geocoding() {
        let place = parse_geocoding(GEOCODING.as_bytes()).unwrap().unwrap();
        assert_eq!(place.name, "Roma, Lazio");
        assert_eq!(
            parse_geocoding(br#"{"generationtime_ms":1}"#).unwrap(),
            None
        );
        let city_state = br#"{"results":[{"name":"Singapore","latitude":1.3,"longitude":103.8,
            "admin1":"Singapore","country":"Singapore"}]}"#;
        assert_eq!(
            parse_geocoding(city_state).unwrap().unwrap().name,
            "Singapore, Singapore"
        );
    }

    #[test]
    fn forecast() {
        let _it = i18n::scoped(i18n::Lang::It);
        let weather = parse_forecast(FORECAST.as_bytes(), "Roma, Lazio").unwrap();
        let labels: Vec<_> = weather.hours.iter().map(Hour::label).collect();
        // 17:00 has no temperature and is skipped.
        assert_eq!(labels, ["Ora", "14", "15", "16", "18", "19"]);
        assert!(!weather.hours[4].is_day);
        assert_eq!(weather.now().code, 2);
        assert_eq!(weather.summary(), "14° · Parzialmente nuvoloso");
        let days: Vec<_> = weather.days.iter().map(Day::label).collect();
        assert_eq!(
            days,
            [
                "Oggi",
                "Domenica",
                "Lunedì",
                "Martedì",
                "Mercoledì",
                "Giovedì"
            ]
        );
        assert_eq!(weather.days[1].precipitation, Some(80));
        // Sunday has its own hours; 18:00 has no temperature.
        let sunday = &weather.days[1].hours;
        let labels: Vec<_> = sunday.iter().map(Hour::label).collect();
        assert_eq!(labels, ["03", "06", "09", "12", "15", "21"]);
        assert_eq!(sunday[2].code, 63);
        assert!(!sunday[0].is_day && sunday[2].is_day);
        assert_eq!(weather.days[2].precipitation, None);
        assert!(parse_forecast(b"{}", "x").is_err());
        let _de = i18n::scoped(i18n::Lang::De);
        assert_eq!(weather.hours[0].label(), "Jetzt");
        assert_eq!(weather.days[1].label(), "Sonntag");
        assert_eq!(weather.summary(), "14° · Teilweise bewölkt");
    }

    #[test]
    fn weekdays() {
        assert_eq!(weekday("2026-12-12"), Some(6));
        assert_eq!(weekday("2024-02-29"), Some(4));
        assert_eq!(weekday("2000-01-01"), Some(6));
        assert_eq!(weekday("garbage"), None);
    }
}
