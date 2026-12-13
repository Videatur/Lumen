//! The places the world clock knows, all embedded:
//!
//! - the cities of the IANA zones (`Asia/Tokyo` is "Tokyo"), several
//!   hundred, from the bundled time zone database;
//! - [`CITIES`]: big cities that have no zone of their own (Milan, Munich,
//!   San Francisco), listed with the most asked first, which also orders
//!   the suggestions while typing;
//! - [`COUNTRIES`]: a country tells the time of its capital;
//! - [`ABBREVIATIONS`] (`CET`, `PST`) and `UTC±h[:mm]`.
//!
//! Names are matched without case or accents (`sao paulo`, `zurich`) in the
//! active language and in English (see [`super::names`] for the
//! translations); in languages with cases, `w Londynie` or `Tokióban` still
//! find London and Tokyo.

use std::collections::HashMap;
use std::sync::OnceLock;

use super::names::{self, ARTICLES};
use super::{Place, Zone};
use crate::i18n::{self, Lang};

/// (English name, IANA zone): cities without a zone of their own, and the
/// best-known ones with a zone, so they come first while typing.
const CITIES: &[(&str, &str)] = &[
    ("Tokyo", "Asia/Tokyo"),
    ("London", "Europe/London"),
    ("New York", "America/New_York"),
    ("Paris", "Europe/Paris"),
    ("Rome", "Europe/Rome"),
    ("Milan", "Europe/Rome"),
    ("Los Angeles", "America/Los_Angeles"),
    ("Berlin", "Europe/Berlin"),
    ("Madrid", "Europe/Madrid"),
    ("Sydney", "Australia/Sydney"),
    ("Dubai", "Asia/Dubai"),
    ("Singapore", "Asia/Singapore"),
    ("Hong Kong", "Asia/Hong_Kong"),
    ("Beijing", "Asia/Shanghai"),
    ("Shanghai", "Asia/Shanghai"),
    ("Moscow", "Europe/Moscow"),
    ("Chicago", "America/Chicago"),
    ("Toronto", "America/Toronto"),
    ("San Francisco", "America/Los_Angeles"),
    ("Washington", "America/New_York"),
    ("Seoul", "Asia/Seoul"),
    ("Bangkok", "Asia/Bangkok"),
    ("New Delhi", "Asia/Kolkata"),
    ("Mumbai", "Asia/Kolkata"),
    ("Istanbul", "Europe/Istanbul"),
    ("Amsterdam", "Europe/Amsterdam"),
    ("Barcelona", "Europe/Madrid"),
    ("Vienna", "Europe/Vienna"),
    ("Prague", "Europe/Prague"),
    ("Lisbon", "Europe/Lisbon"),
    ("Athens", "Europe/Athens"),
    ("Dublin", "Europe/Dublin"),
    ("Brussels", "Europe/Brussels"),
    ("Zurich", "Europe/Zurich"),
    ("Geneva", "Europe/Zurich"),
    ("Munich", "Europe/Berlin"),
    ("Stockholm", "Europe/Stockholm"),
    ("Copenhagen", "Europe/Copenhagen"),
    ("Oslo", "Europe/Oslo"),
    ("Helsinki", "Europe/Helsinki"),
    ("Warsaw", "Europe/Warsaw"),
    ("Budapest", "Europe/Budapest"),
    ("Bucharest", "Europe/Bucharest"),
    ("Sofia", "Europe/Sofia"),
    ("Kyiv", "Europe/Kyiv"),
    ("Cairo", "Africa/Cairo"),
    ("Jerusalem", "Asia/Jerusalem"),
    ("Tel Aviv", "Asia/Jerusalem"),
    ("Tehran", "Asia/Tehran"),
    ("Riyadh", "Asia/Riyadh"),
    ("Mexico City", "America/Mexico_City"),
    ("Sao Paulo", "America/Sao_Paulo"),
    ("Rio de Janeiro", "America/Sao_Paulo"),
    ("Buenos Aires", "America/Argentina/Buenos_Aires"),
    ("Santiago", "America/Santiago"),
    ("Lima", "America/Lima"),
    ("Bogota", "America/Bogota"),
    ("Havana", "America/Havana"),
    ("Vancouver", "America/Vancouver"),
    ("Montreal", "America/Toronto"),
    ("Miami", "America/New_York"),
    ("Boston", "America/New_York"),
    ("Las Vegas", "America/Los_Angeles"),
    ("Seattle", "America/Los_Angeles"),
    ("Denver", "America/Denver"),
    ("Honolulu", "Pacific/Honolulu"),
    ("Melbourne", "Australia/Melbourne"),
    ("Auckland", "Pacific/Auckland"),
    ("Johannesburg", "Africa/Johannesburg"),
    ("Cape Town", "Africa/Johannesburg"),
    ("Nairobi", "Africa/Nairobi"),
    ("Lagos", "Africa/Lagos"),
    ("Jakarta", "Asia/Jakarta"),
    ("Manila", "Asia/Manila"),
    ("Kuala Lumpur", "Asia/Kuala_Lumpur"),
    ("Taipei", "Asia/Taipei"),
    ("Hanoi", "Asia/Bangkok"),
    ("Ho Chi Minh", "Asia/Ho_Chi_Minh"),
    ("Kathmandu", "Asia/Kathmandu"),
    ("Karachi", "Asia/Karachi"),
    ("Osaka", "Asia/Tokyo"),
    ("Naples", "Europe/Rome"),
    ("Turin", "Europe/Rome"),
    ("Florence", "Europe/Rome"),
    ("Venice", "Europe/Rome"),
    ("Genoa", "Europe/Rome"),
    ("Bologna", "Europe/Rome"),
    ("Palermo", "Europe/Rome"),
    ("Bari", "Europe/Rome"),
    ("Catania", "Europe/Rome"),
    ("Verona", "Europe/Rome"),
    ("Pisa", "Europe/Rome"),
    ("Valencia", "Europe/Madrid"),
    ("Seville", "Europe/Madrid"),
    ("Hamburg", "Europe/Berlin"),
    ("Frankfurt", "Europe/Berlin"),
    ("Cologne", "Europe/Berlin"),
    ("Lyon", "Europe/Paris"),
    ("Marseille", "Europe/Paris"),
    ("Nice", "Europe/Paris"),
    ("Manchester", "Europe/London"),
    ("Edinburgh", "Europe/London"),
    ("Porto", "Europe/Lisbon"),
    ("Kraków", "Europe/Warsaw"),
    ("Gdańsk", "Europe/Warsaw"),
    ("Saint Petersburg", "Europe/Moscow"),
    ("Rotterdam", "Europe/Amsterdam"),
    ("Antwerp", "Europe/Brussels"),
    ("Gothenburg", "Europe/Stockholm"),
    ("Thessaloniki", "Europe/Athens"),
    ("Ankara", "Europe/Istanbul"),
    ("Riga", "Europe/Riga"),
    ("Vilnius", "Europe/Vilnius"),
    ("Tallinn", "Europe/Tallinn"),
    ("Ljubljana", "Europe/Ljubljana"),
    ("Zagreb", "Europe/Zagreb"),
    ("Bratislava", "Europe/Bratislava"),
    ("Belgrade", "Europe/Belgrade"),
    ("Luxembourg", "Europe/Luxembourg"),
    ("Malta", "Europe/Malta"),
    ("Nicosia", "Asia/Nicosia"),
    ("Reykjavik", "Atlantic/Reykjavik"),
    ("Minsk", "Europe/Minsk"),
    ("Chisinau", "Europe/Chisinau"),
    ("Monaco", "Europe/Monaco"),
    ("Vatican", "Europe/Vatican"),
    ("Andorra", "Europe/Andorra"),
    ("San Marino", "Europe/San_Marino"),
    ("Baghdad", "Asia/Baghdad"),
    ("Damascus", "Asia/Damascus"),
    ("Beirut", "Asia/Beirut"),
    ("Doha", "Asia/Qatar"),
    ("Abu Dhabi", "Asia/Dubai"),
    ("Mecca", "Asia/Riyadh"),
    ("Kabul", "Asia/Kabul"),
    ("Islamabad", "Asia/Karachi"),
    ("Algiers", "Africa/Algiers"),
    ("Tunis", "Africa/Tunis"),
    ("Casablanca", "Africa/Casablanca"),
    ("Caracas", "America/Caracas"),
    ("Phoenix", "America/Phoenix"),
    ("Anchorage", "America/Anchorage"),
    ("Houston", "America/Chicago"),
    ("Dallas", "America/Chicago"),
    ("Atlanta", "America/New_York"),
    ("Philadelphia", "America/New_York"),
    ("San Diego", "America/Los_Angeles"),
    ("Ottawa", "America/Toronto"),
    ("Brasília", "America/Sao_Paulo"),
    ("Shenzhen", "Asia/Shanghai"),
    ("Guangzhou", "Asia/Shanghai"),
    ("Delhi", "Asia/Kolkata"),
    ("Bangalore", "Asia/Kolkata"),
    ("Kyoto", "Asia/Tokyo"),
    ("Canberra", "Australia/Sydney"),
    ("Wellington", "Pacific/Auckland"),
    ("Brisbane", "Australia/Brisbane"),
    ("Perth", "Australia/Perth"),
];

/// (English name, zone of the capital, the capital when the country spans
/// several zones, so the answer says which one it is).
const COUNTRIES: &[(&str, &str, Option<&str>)] = &[
    ("Italy", "Europe/Rome", None),
    ("France", "Europe/Paris", None),
    ("Germany", "Europe/Berlin", None),
    ("Spain", "Europe/Madrid", None),
    ("Portugal", "Europe/Lisbon", None),
    ("United Kingdom", "Europe/London", None),
    ("Ireland", "Europe/Dublin", None),
    ("Netherlands", "Europe/Amsterdam", None),
    ("Belgium", "Europe/Brussels", None),
    ("Switzerland", "Europe/Zurich", None),
    ("Austria", "Europe/Vienna", None),
    ("Denmark", "Europe/Copenhagen", None),
    ("Sweden", "Europe/Stockholm", None),
    ("Norway", "Europe/Oslo", None),
    ("Finland", "Europe/Helsinki", None),
    ("Iceland", "Atlantic/Reykjavik", None),
    ("Poland", "Europe/Warsaw", None),
    ("Czechia", "Europe/Prague", None),
    ("Slovakia", "Europe/Bratislava", None),
    ("Hungary", "Europe/Budapest", None),
    ("Slovenia", "Europe/Ljubljana", None),
    ("Croatia", "Europe/Zagreb", None),
    ("Romania", "Europe/Bucharest", None),
    ("Bulgaria", "Europe/Sofia", None),
    ("Greece", "Europe/Athens", None),
    ("Cyprus", "Asia/Nicosia", None),
    ("Estonia", "Europe/Tallinn", None),
    ("Latvia", "Europe/Riga", None),
    ("Lithuania", "Europe/Vilnius", None),
    ("Serbia", "Europe/Belgrade", None),
    ("Ukraine", "Europe/Kyiv", None),
    ("Turkey", "Europe/Istanbul", None),
    ("Russia", "Europe/Moscow", Some("Moscow")),
    ("United States", "America/New_York", Some("Washington")),
    ("Canada", "America/Toronto", Some("Ottawa")),
    ("Mexico", "America/Mexico_City", Some("Mexico City")),
    ("Brazil", "America/Sao_Paulo", Some("Brasília")),
    ("Argentina", "America/Argentina/Buenos_Aires", None),
    ("Chile", "America/Santiago", None),
    ("Colombia", "America/Bogota", None),
    ("Peru", "America/Lima", None),
    ("Cuba", "America/Havana", None),
    ("China", "Asia/Shanghai", None),
    ("Japan", "Asia/Tokyo", None),
    ("South Korea", "Asia/Seoul", None),
    ("India", "Asia/Kolkata", None),
    ("Pakistan", "Asia/Karachi", None),
    ("Thailand", "Asia/Bangkok", None),
    ("Vietnam", "Asia/Ho_Chi_Minh", None),
    ("Indonesia", "Asia/Jakarta", Some("Jakarta")),
    ("Philippines", "Asia/Manila", None),
    ("Malaysia", "Asia/Kuala_Lumpur", None),
    ("Israel", "Asia/Jerusalem", None),
    ("Saudi Arabia", "Asia/Riyadh", None),
    ("United Arab Emirates", "Asia/Dubai", None),
    ("Iran", "Asia/Tehran", None),
    ("Egypt", "Africa/Cairo", None),
    ("Morocco", "Africa/Casablanca", None),
    ("South Africa", "Africa/Johannesburg", None),
    ("Nigeria", "Africa/Lagos", None),
    ("Kenya", "Africa/Nairobi", None),
    ("Australia", "Australia/Sydney", Some("Canberra")),
    ("New Zealand", "Pacific/Auckland", None),
    ("Taiwan", "Asia/Taipei", None),
];

/// Common zone abbreviations, written in capitals in the answer.
const ABBREVIATIONS: &[(&str, &str)] = &[
    ("UTC", "UTC"),
    ("GMT", "UTC"),
    ("CET", "Europe/Berlin"),
    ("CEST", "Europe/Berlin"),
    ("EET", "Europe/Athens"),
    ("EEST", "Europe/Athens"),
    ("WET", "Europe/Lisbon"),
    ("WEST", "Europe/Lisbon"),
    ("BST", "Europe/London"),
    ("MSK", "Europe/Moscow"),
    ("EST", "America/New_York"),
    ("EDT", "America/New_York"),
    ("CST", "America/Chicago"),
    ("CDT", "America/Chicago"),
    ("MST", "America/Denver"),
    ("MDT", "America/Denver"),
    ("PST", "America/Los_Angeles"),
    ("PDT", "America/Los_Angeles"),
    ("IST", "Asia/Kolkata"),
    ("JST", "Asia/Tokyo"),
    ("KST", "Asia/Seoul"),
    ("HKT", "Asia/Hong_Kong"),
    ("SGT", "Asia/Singapore"),
    ("AEST", "Australia/Sydney"),
    ("AEDT", "Australia/Sydney"),
    ("NZST", "Pacific/Auckland"),
];

/// IANA areas whose last component is a place name.
const AREAS: &[&str] = &[
    "Africa",
    "America",
    "Antarctica",
    "Arctic",
    "Asia",
    "Atlantic",
    "Australia",
    "Europe",
    "Indian",
    "Pacific",
];

/// Text without case, accents, dots and repeated spaces, for matching:
/// `São Paulo` → `sao paulo`, `Ħamrun` → `hamrun`, `Αθήνα` → `αθηνα`.
pub fn fold(text: &str) -> String {
    let mut mapped = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match base_letter(c) {
            Some(base) => mapped.push_str(base),
            None => match c {
                '.' | ',' => {}
                '-' | '_' => mapped.push(' '),
                '’' => mapped.push('\''),
                c => mapped.push(c),
            },
        }
    }
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The letter without its accent, for the Latin and Greek letters of the
/// supported languages.
fn base_letter(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        'þ' => "th",
        'ά' => "α",
        'έ' => "ε",
        'ή' => "η",
        'ί' | 'ϊ' | 'ΐ' => "ι",
        'ό' => "ο",
        'ύ' | 'ϋ' | 'ΰ' => "υ",
        'ώ' => "ω",
        'ς' => "σ",
        'ѝ' => "и",
        _ => return None,
    })
}

/// A place before translation.
#[derive(Debug)]
struct Canonical {
    name: String,
    zone: String,
    capital: Option<&'static str>,
    /// Abbreviations are shown as typed in capitals.
    is_abbreviation: bool,
}

/// Every place, in suggestion order, with an index by English name.
#[derive(Debug, Default)]
struct World {
    places: Vec<Canonical>,
    by_name: HashMap<String, usize>,
}

fn world() -> &'static World {
    static WORLD: OnceLock<World> = OnceLock::new();
    WORLD.get_or_init(|| {
        let mut world = World::default();
        let add = |world: &mut World,
                   name: String,
                   zone: &str,
                   capital: Option<&'static str>,
                   is_abbreviation: bool| {
            if world.by_name.contains_key(&name) {
                return;
            }
            world.by_name.insert(name.clone(), world.places.len());
            world.places.push(Canonical {
                name,
                zone: zone.to_owned(),
                capital,
                is_abbreviation,
            });
        };
        for &(name, zone) in CITIES {
            add(&mut world, name.to_owned(), zone, None, false);
        }
        for &(name, zone, capital) in COUNTRIES {
            add(&mut world, name.to_owned(), zone, capital, false);
        }
        // English aliases already name these places ("Kiev", "Calcutta").
        let aliases: Vec<String> = names::of(Lang::En).iter().map(|(_, a)| fold(a)).collect();
        let mut zones: Vec<String> = jiff::tz::db()
            .available()
            .map(|name| name.as_str().to_owned())
            .filter(|name| !name.starts_with("Etc/"))
            .collect();
        zones.sort_unstable();
        let mut seen: Vec<String> = world.places.iter().map(|p| fold(&p.name)).collect();
        seen.extend(aliases);
        for zone in &zones {
            let Some((area, city)) = zone.rsplit_once('/') else {
                continue;
            };
            if !AREAS.contains(&area.split('/').next().unwrap_or(area)) {
                continue;
            }
            let name = city.replace('_', " ");
            let key = fold(&name);
            if !seen.contains(&key) {
                seen.push(key);
                add(&mut world, name, zone, None, false);
            }
        }
        for &(name, zone) in ABBREVIATIONS {
            add(&mut world, name.to_owned(), zone, None, true);
        }
        world
    })
}

/// One way to write a place in a language.
#[derive(Debug)]
struct Key {
    folded: String,
    place: usize,
}

/// Every name of every place in `lang` and in English, in suggestion order.
fn keys(lang: Lang) -> &'static [Key] {
    static KEYS: [OnceLock<Vec<Key>>; Lang::ALL.len()] =
        [const { OnceLock::new() }; Lang::ALL.len()];
    let slot = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0);
    KEYS[slot].get_or_init(|| {
        let world = world();
        let mut keys: Vec<Key> = Vec::new();
        let mut push = |name: &str, place: usize| {
            let folded = fold(name);
            if !keys.iter().any(|k| k.folded == folded && k.place == place) {
                keys.push(Key { folded, place });
            }
        };
        let tables = [
            Some(names::of(Lang::En)),
            (lang != Lang::En).then(|| names::of(lang)),
        ];
        for (place, canonical) in world.places.iter().enumerate() {
            push(&canonical.name, place);
        }
        for table in tables.into_iter().flatten() {
            for &(english, local) in table {
                let Some(&place) = world.by_name.get(english) else {
                    continue;
                };
                push(local, place);
                // "il-Ġappun" is also "Ġappun", "an Fhrainc" also "Fhrainc".
                for article in ARTICLES {
                    if let Some(bare) = fold(local).strip_prefix(article) {
                        push(bare, place);
                    }
                }
            }
        }
        // Stable: equal places keep the order above.
        keys.sort_by_key(|k| k.place);
        keys
    })
}

/// The name of a place in `lang` ("Londra"); English when untranslated.
fn display(lang: Lang, canonical: &Canonical) -> String {
    let name = |english: &str| -> String {
        if lang == Lang::En {
            return english.to_owned();
        }
        names::of(lang)
            .iter()
            .find(|(e, _)| *e == english)
            .map_or_else(|| english.to_owned(), |(_, local)| (*local).to_owned())
    };
    let own = if canonical.is_abbreviation {
        canonical.name.clone()
    } else {
        name(&canonical.name)
    };
    match canonical.capital {
        Some(capital) => format!("{own} ({})", name(capital)),
        None => own,
    }
}

fn place(lang: Lang, index: usize) -> Place {
    let canonical = &world().places[index];
    Place {
        name: display(lang, canonical),
        zone: if canonical.zone == "UTC" {
            Zone::Fixed(0)
        } else {
            Zone::Iana(&canonical.zone)
        },
    }
}

/// `utc+3`, `gmt-5`, `utc+05:30` (lower case, no spaces) as a name and an
/// offset in seconds.
fn parse_utc(compact: &str) -> Option<(String, i32)> {
    let rest = compact
        .strip_prefix("utc")
        .or_else(|| compact.strip_prefix("gmt"))?;
    let (sign, rest) = match rest.chars().next()? {
        '+' => (1, &rest[1..]),
        '-' | '−' => (-1, &rest[rest.chars().next()?.len_utf8()..]),
        _ => return None,
    };
    let (hours, minutes) = rest.split_once(':').unwrap_or((rest, "0"));
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if hours > 14 || !(0..60).contains(&minutes) {
        return None;
    }
    let name = if minutes == 0 {
        format!("UTC{}{hours}", if sign > 0 { '+' } else { '−' })
    } else {
        format!(
            "UTC{}{hours}:{minutes:02}",
            if sign > 0 { '+' } else { '−' }
        )
    };
    Some((name, sign * (hours * 3600 + minutes * 60)))
}

/// Shortest text that is looked up while typing.
const MIN_PREFIX_CHARS: usize = 3;
/// A declined form adds at most this many letters to the stem
/// (`Tokio` → `Tokiossa`, `Londyn` → `Londynie`).
const MAX_ENDING_CHARS: usize = 4;

/// The places named `text`: the exact match, otherwise up to `max` names
/// starting with it, otherwise a declined form of a name.
pub(super) fn find(text: &str, max: usize) -> Vec<Place> {
    lookup(text, Some(max))
}

/// The place named exactly `text` (or a declined form of its name), never
/// a suggestion: `8 mil` must not become 8:00 in Milan.
pub(super) fn find_exact(text: &str) -> Option<Place> {
    lookup(text, None).into_iter().next()
}

/// `suggestions`: how many names starting with `text` to offer, or `None`
/// for none.
fn lookup(text: &str, suggestions: Option<usize>) -> Vec<Place> {
    let lang = i18n::lang();
    let folded = fold(text);
    if folded.chars().count() < 2 {
        return Vec::new();
    }
    let compact: String = text.to_lowercase().split_whitespace().collect();
    if let Some((name, seconds)) = parse_utc(&compact) {
        return vec![Place {
            name,
            zone: Zone::Fixed(seconds),
        }];
    }
    let keys = keys(lang);
    if let Some(key) = keys.iter().find(|k| k.folded == folded) {
        return vec![place(lang, key.place)];
    }
    let mut found: Vec<usize> = Vec::new();
    if let Some(max) = suggestions
        && folded.chars().count() >= MIN_PREFIX_CHARS
    {
        for key in keys.iter().filter(|k| k.folded.starts_with(&folded)) {
            if !found.contains(&key.place) {
                found.push(key.place);
            }
            if found.len() == max {
                break;
            }
        }
    }
    if found.is_empty()
        && let Some(index) = declined(keys, &folded)
    {
        found.push(index);
    }
    found.into_iter().map(|i| place(lang, i)).collect()
}

/// The place whose name, less up to two final letters, starts `folded`
/// with a short ending: the longest such stem wins.
fn declined(keys: &[Key], folded: &str) -> Option<usize> {
    let length = folded.chars().count();
    keys.iter()
        .filter_map(|key| {
            let chars: Vec<char> = key.folded.chars().collect();
            (0..=2.min(chars.len())).find_map(|cut| {
                let stem: String = chars[..chars.len() - cut].iter().collect();
                let stem_len = chars.len() - cut;
                let ending = length.checked_sub(stem_len)?;
                // A declined form is at most one letter shorter than the
                // name (`Londonas` → `Londone`), never a fragment of it.
                let long_enough =
                    (stem_len >= 4 || (stem_len == 3 && ending <= 2)) && length + 1 >= chars.len();
                (long_enough && ending <= MAX_ENDING_CHARS && folded.starts_with(&stem))
                    .then_some((stem_len, key.place))
            })
        })
        .max_by_key(|&(stem_len, place)| (stem_len, std::cmp::Reverse(place)))
        .map(|(_, place)| place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::scoped;

    fn names_of(text: &str) -> Vec<String> {
        find(text, 3).into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn folding() {
        assert_eq!(fold("  São   Paulo "), "sao paulo");
        assert_eq!(fold("Zürich"), "zurich");
        assert_eq!(fold("Washington, D.C."), "washington dc");
        assert_eq!(fold("Mexico-Stadt"), "mexico stadt");
        assert_eq!(fold("ΑΘΉΝΑ"), "αθηνα");
        assert_eq!(fold("København"), "kobenhavn");
        assert_eq!(fold("x'Ħin"), "x'hin");
    }

    #[test]
    fn every_zone_exists() {
        for place in &world().places {
            assert!(
                jiff::tz::TimeZone::get(&place.zone).is_ok(),
                "{}: {}",
                place.name,
                place.zone
            );
        }
        assert!(world().places.len() > 400, "IANA cities are included");
    }

    #[test]
    fn every_translation_names_a_place() {
        let world = world();
        for lang in Lang::ALL {
            for (english, local) in names::of(lang) {
                assert!(
                    world.by_name.contains_key(*english),
                    "{lang:?}: {english} ({local})"
                );
            }
        }
    }

    #[test]
    fn italian_names() {
        let _it = scoped(Lang::It);
        assert_eq!(names_of("Londra"), ["Londra"]);
        assert_eq!(names_of("london"), ["Londra"], "English always works");
        assert_eq!(names_of("monaco di baviera"), ["Monaco di Baviera"]);
        assert_eq!(names_of("Giappone"), ["Giappone"]);
        assert_eq!(names_of("stati uniti"), ["Stati Uniti (Washington)"]);
        assert_eq!(names_of("usa"), ["Stati Uniti (Washington)"]);
        assert_eq!(names_of("sao paulo"), ["San Paolo"]);
        assert_eq!(names_of("Kolkata"), ["Kolkata"], "IANA city");
        assert_eq!(names_of("cet"), ["CET"]);
        assert_eq!(names_of("utc-3"), ["UTC−3"]);
        assert_eq!(names_of("gmt +5:30"), ["UTC+5:30"]);
        assert!(names_of("utc+20").is_empty());
    }

    #[test]
    fn suggestions_while_typing() {
        let _it = scoped(Lang::It);
        assert_eq!(names_of("lond"), ["Londra"]);
        assert_eq!(
            names_of("new"),
            ["New York", "Nuova Delhi", "Nuova Zelanda"]
        );
        assert_eq!(
            names_of("san"),
            ["San Francisco", "San Paolo", "Santiago del Cile"]
        );
        assert!(names_of("lo").is_empty(), "too short");
        assert!(names_of("qqqq").is_empty());
    }

    #[test]
    fn declined_forms() {
        let _pl = scoped(Lang::Pl);
        assert_eq!(names_of("Londynie"), ["Londyn"]);
        assert_eq!(names_of("Paryżu"), ["Paryż"]);
        let _fi = scoped(Lang::Fi);
        assert_eq!(names_of("Tokiossa"), ["Tokio"]);
        let _hu = scoped(Lang::Hu);
        assert_eq!(names_of("Tokióban"), ["Tokió"]);
        let _lt = scoped(Lang::Lt);
        assert_eq!(names_of("Londone"), ["Londonas"]);
    }

    #[test]
    fn articles_and_scripts() {
        let _mt = scoped(Lang::Mt);
        assert_eq!(names_of("il-Ġappun"), ["il-Ġappun"]);
        assert_eq!(names_of("Gappun"), ["il-Ġappun"]);
        let _ga = scoped(Lang::Ga);
        assert_eq!(names_of("Fhrainc"), ["an Fhrainc"]);
        let _el = scoped(Lang::El);
        assert_eq!(names_of("ΑΘΗΝΑ"), ["Αθήνα"]);
        let _bg = scoped(Lang::Bg);
        assert_eq!(names_of("токио"), ["Токио"]);
    }
}
