//! Recognizes weather questions in the active language and in English:
//! `meteo Roma`, `che tempo fa a Roma`, `Wetter in Berlin`,
//! `météo à Paris`, `weather in Denver, CO`, `Roma meteo`.

use crate::i18n::{self, Messages};
use crate::util::{strip_suffix_word, strip_word};

/// Places shorter than this are not looked up (the geocoder needs two).
const MIN_PLACE_CHARS: usize = 2;

/// A weather question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeatherQuery {
    /// The place asked for; `None` means the default city.
    pub place: Option<String>,
}

fn place(text: &str) -> Option<WeatherQuery> {
    let text = text.trim().trim_end_matches('?').trim_end();
    if text.is_empty() {
        return Some(WeatherQuery { place: None });
    }
    (text.chars().count() >= MIN_PLACE_CHARS).then(|| WeatherQuery {
        place: Some(text.to_owned()),
    })
}

/// The weather question asked by `raw`, if any, in the active language or
/// in English.
pub fn parse_query(raw: &str) -> Option<WeatherQuery> {
    let text = raw.trim();
    i18n::keyword_languages().find_map(|m| parse_in(m, text))
}

fn parse_in(m: &Messages, text: &str) -> Option<WeatherQuery> {
    for &(prefix, needs_preposition) in m.weather_prefixes {
        let Some(rest) = strip_word(text, prefix) else {
            continue;
        };
        // "meteo a Roma": drop the preposition, but only once a place follows.
        let after_preposition = m
            .weather_prepositions
            .iter()
            .find_map(|p| strip_word(rest, p).filter(|r| !r.is_empty()));
        return match (after_preposition, needs_preposition) {
            (Some(place_text), _) => place(place_text),
            (None, false) => place(rest),
            (None, true) => None,
        };
    }
    m.weather_suffixes
        .iter()
        .find_map(|s| strip_suffix_word(text, s))
        .and_then(|rest| place(rest).filter(|q| q.place.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};

    #[allow(
        clippy::option_option,
        reason = "not a question / default city / place"
    )]
    fn place_of(raw: &str) -> Option<Option<String>> {
        parse_query(raw).map(|q| q.place)
    }

    #[test]
    fn questions() {
        let _it = scoped(Lang::It);
        let roma = Some(Some("Roma".to_owned()));
        for raw in [
            "meteo Roma",
            "Meteo a Roma",
            "METEO di Roma",
            "che tempo fa a Roma?",
            "tempo a Roma",
            "previsioni Roma",
            "previsioni meteo per Roma",
            "weather Roma",
            "weather in Roma",
            "Roma meteo",
            "Roma weather",
        ] {
            assert_eq!(place_of(raw), roma, "{raw}");
        }
        assert_eq!(
            place_of("weather in Denver, CO"),
            Some(Some("Denver, CO".to_owned()))
        );
        assert_eq!(
            place_of("meteo reggio emilia"),
            Some(Some("reggio emilia".to_owned()))
        );
        assert_eq!(
            place_of("meteo Città di Castello"),
            Some(Some("Città di Castello".to_owned()))
        );
        // A town whose name is a preposition-like word still works alone.
        assert_eq!(place_of("meteo ad"), Some(Some("ad".to_owned())));
    }

    #[test]
    fn default_city() {
        let _it = scoped(Lang::It);
        for raw in ["meteo", " Weather ", "che tempo fa", "previsioni del tempo"] {
            assert_eq!(place_of(raw), Some(None), "{raw}");
        }
    }

    #[test]
    fn not_weather() {
        let _it = scoped(Lang::It);
        for raw in [
            "tempo",
            "tempo reale",
            "meteorite",
            "weatherbug",
            "temporale",
            "note",
            "meteo r",
            "meteo a r",
        ] {
            assert_eq!(place_of(raw), None, "{raw}");
        }
        assert_eq!(place_of("x meteo"), None);
    }

    #[test]
    fn other_languages() {
        let berlin = Some(Some("Berlin".to_owned()));
        let _de = scoped(Lang::De);
        assert_eq!(place_of("Wetter in Berlin"), berlin);
        assert_eq!(place_of("WETTER Berlin"), berlin);
        assert_eq!(place_of("Berlin Wetter"), berlin);
        assert_eq!(
            place_of("weather in Berlin"),
            berlin,
            "English always works"
        );
        assert_eq!(place_of("meteo Berlin"), None, "Italian only in Italian");
        let _fr = scoped(Lang::Fr);
        assert_eq!(place_of("Météo à Paris"), Some(Some("Paris".to_owned())));
        assert_eq!(
            place_of("quel temps fait-il à Lyon ?"),
            Some(Some("Lyon".to_owned()))
        );
        assert_eq!(place_of("temps"), None);
        let _el = scoped(Lang::El);
        assert_eq!(
            place_of("ΚΑΙΡΌΣ στην Αθήνα"),
            Some(Some("Αθήνα".to_owned()))
        );
        assert_eq!(place_of("Αθήνα καιρός"), Some(Some("Αθήνα".to_owned())));
        let _pl = scoped(Lang::Pl);
        assert_eq!(place_of("pogoda"), Some(None));
        assert_eq!(
            place_of("pogoda w Krakowie"),
            Some(Some("Krakowie".to_owned()))
        );
    }
}
