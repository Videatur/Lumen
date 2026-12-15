//! The weather row (`meteo Roma`, `weather in Denver`).

use super::Provider;
use crate::matcher::Query;
use crate::weather::{Lookup, WEATHER_ID, Weather, WeatherService, parse_query};
use crate::{Action, ItemKind, SearchItem, i18n};

/// Above everything else, like the calculator: it becomes the top hit.
const WEATHER_SCORE: u32 = 10_000;

/// The weather row of `meteo Roma`. Only reads the forecast cache; the UI
/// downloads missing forecasts and searches again.
#[derive(Debug, Clone)]
pub struct WeatherProvider {
    service: WeatherService,
    default_city: String,
}

impl WeatherProvider {
    /// A provider reading the cache of `service`; a bare `meteo` shows
    /// `default_city`.
    pub fn new(service: WeatherService, default_city: String) -> Self {
        Self {
            service,
            default_city,
        }
    }

    /// The place asked for by `raw` (the default city for a bare `meteo`).
    pub fn place(&self, raw: &str) -> Option<String> {
        let query = parse_query(raw)?;
        let place = query.place.unwrap_or_else(|| self.default_city.clone());
        (!place.trim().is_empty()).then_some(place)
    }
}

impl Provider for WeatherProvider {
    fn name(&self) -> &'static str {
        "weather"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        let Some(place) = self.place(query.text) else {
            return;
        };
        let m = i18n::t();
        let when = parse_query(query.text).and_then(|q| q.when);
        let (title, subtitle) = match self.service.lookup(&place).0 {
            Lookup::Ready(weather) => {
                let summary = match when {
                    Some(when) => weather.day_index(when).map_or_else(
                        || m.weather_unavailable.to_owned(),
                        |i| Weather::day_summary(&weather.days[i]),
                    ),
                    None => weather.summary(),
                };
                (i18n::fill(m.weather_in, &weather.place), summary)
            }
            Lookup::Pending => (
                i18n::fill(m.weather_in, &place),
                m.weather_loading.to_owned(),
            ),
            Lookup::NotFound => (
                i18n::fill(m.weather_in, &place),
                m.weather_not_found.to_owned(),
            ),
            Lookup::Failed(_) => (
                i18n::fill(m.weather_in, &place),
                m.weather_unavailable.to_owned(),
            ),
        };
        // Local only: Enter copies the forecast, nothing is searched online.
        let copied = format!("{title}: {subtitle}");
        out.push(SearchItem {
            id: WEATHER_ID.to_owned(),
            title,
            subtitle,
            kind: ItemKind::Weather,
            action: Action::CopyToClipboard(copied),
            secondary_action: None,
            score: WEATHER_SCORE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> WeatherProvider {
        WeatherProvider::new(WeatherService::default(), "Roma".into())
    }

    fn search(raw: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        provider().search(&Query::parse(raw).unwrap(), &mut out);
        out
    }

    #[test]
    fn weather_row() {
        let _it = i18n::scoped(i18n::Lang::It);
        let items = search("meteo a Milano");
        assert_eq!(items[0].title, "Meteo a Milano");
        assert_eq!(items[0].subtitle, "Caricamento previsioni…");
        assert_eq!(
            items[0].action,
            Action::CopyToClipboard("Meteo a Milano: Caricamento previsioni…".into())
        );
        assert_eq!(search("meteo")[0].title, "Meteo a Roma");
        assert!(search("notepad").is_empty());
    }

    #[test]
    fn no_default_city() {
        let _it = i18n::scoped(i18n::Lang::It);
        let p = WeatherProvider::new(WeatherService::default(), String::new());
        assert_eq!(p.place("meteo"), None);
        assert_eq!(p.place("meteo Bari").as_deref(), Some("Bari"));
    }
}
