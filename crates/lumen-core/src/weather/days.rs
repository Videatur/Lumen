//! Words for days ("domani", "Freitag", "w piątek"), in every language.
//!
//! Today and the plain weekday names come from [`Messages`]; the table here
//! adds the other days and the inflected forms. Everything is compared
//! without case and accents.

use super::query::When;
use crate::i18n::{self, Lang};
use crate::world_clock::fold;

/// Places that end with the name of a day.
const PLACES: &[&str] = &["santo domingo"];

struct DayWords {
    /// Other words for today.
    today: &'static [&'static str],
    tomorrow: &'static [&'static str],
    after_tomorrow: &'static [&'static str],
    /// Other forms of the weekdays, 0 is Sunday.
    weekdays: &'static [(u8, &'static str)],
    /// Words that may precede the day ("on", "w", "para el").
    prepositions: &'static [&'static str],
}

/// The table row of a language.
const fn row(
    today: &'static [&'static str],
    tomorrow: &'static [&'static str],
    after_tomorrow: &'static [&'static str],
    weekdays: &'static [(u8, &'static str)],
    prepositions: &'static [&'static str],
) -> DayWords {
    DayWords {
        today,
        tomorrow,
        after_tomorrow,
        weekdays,
        prepositions,
    }
}

#[allow(clippy::too_many_lines, reason = "a table, one row per language")]
const fn of(lang: Lang) -> DayWords {
    match lang {
        Lang::Bg => row(&[], &["утре"], &["вдругиден"], &[], &["в", "във", "за"]),
        Lang::Cs => row(
            &[],
            &["zítra"],
            &["pozítří"],
            &[(0, "neděli"), (3, "středu"), (6, "sobotu")],
            &["v", "ve", "na", "pro"],
        ),
        Lang::Da => row(
            &["idag"],
            &["i morgen", "imorgen"],
            &["i overmorgen", "overmorgen"],
            &[],
            &["på", "for"],
        ),
        Lang::De => row(
            &[],
            &["morgen"],
            &["übermorgen", "uebermorgen"],
            &[(6, "sonnabend")],
            &["am", "für", "für den"],
        ),
        Lang::El => row(
            &[],
            &["αύριο"],
            &["μεθαύριο"],
            &[],
            &["την", "το", "για", "για την", "για το"],
        ),
        Lang::En => row(
            &[],
            &["tomorrow"],
            &["day after tomorrow", "the day after tomorrow"],
            &[],
            &["on", "for", "this"],
        ),
        Lang::Es => row(
            &[],
            &["mañana"],
            &["pasado mañana"],
            &[],
            &["el", "de", "del", "para", "para el"],
        ),
        Lang::Et => row(
            &[],
            &["homme"],
            &["ülehomme"],
            &[
                (0, "pühapäeval"),
                (1, "esmaspäeval"),
                (2, "teisipäeval"),
                (3, "kolmapäeval"),
                (4, "neljapäeval"),
                (5, "reedel"),
                (6, "laupäeval"),
            ],
            &[],
        ),
        Lang::Fi => row(
            &[],
            &["huomenna"],
            &["ylihuomenna"],
            &[
                (0, "sunnuntaina"),
                (1, "maanantaina"),
                (2, "tiistaina"),
                (3, "keskiviikkona"),
                (4, "torstaina"),
                (5, "perjantaina"),
                (6, "lauantaina"),
            ],
            &[],
        ),
        Lang::Fr => row(
            &[],
            &["demain"],
            &["après-demain"],
            &[],
            &["le", "ce", "de", "pour", "pour le"],
        ),
        Lang::Ga => row(&[], &["amárach"], &["arú amárach", "amanathar"], &[], &[]),
        Lang::Hr => row(
            &[],
            &["sutra"],
            &["prekosutra"],
            &[(0, "nedjelju"), (3, "srijedu"), (6, "subotu")],
            &["u", "za"],
        ),
        Lang::Hu => row(
            &[],
            &["holnap"],
            &["holnapután"],
            &[
                (1, "hétfőn"),
                (2, "kedden"),
                (3, "szerdán"),
                (4, "csütörtökön"),
                (5, "pénteken"),
                (6, "szombaton"),
            ],
            &[],
        ),
        Lang::It => row(
            &[],
            &["domani"],
            &["dopodomani", "dopo domani"],
            &[],
            &["di", "per", "il", "per il"],
        ),
        Lang::Lt => row(
            &[],
            &["rytoj"],
            &["poryt"],
            &[
                (0, "sekmadienį"),
                (1, "pirmadienį"),
                (2, "antradienį"),
                (3, "trečiadienį"),
                (4, "ketvirtadienį"),
                (5, "penktadienį"),
                (6, "šeštadienį"),
            ],
            &[],
        ),
        Lang::Lv => row(
            &[],
            &["rīt"],
            &["parīt"],
            &[
                (0, "svētdien"),
                (1, "pirmdien"),
                (2, "otrdien"),
                (3, "trešdien"),
                (4, "ceturtdien"),
                (5, "piektdien"),
                (6, "sestdien"),
            ],
            &[],
        ),
        Lang::Mt => row(
            &[],
            &["għada"],
            &["pitgħada"],
            &[
                (0, "ħadd"),
                (1, "tnejn"),
                (2, "tlieta"),
                (3, "erbgħa"),
                (4, "ħamis"),
                (5, "ġimgħa"),
                (6, "sibt"),
            ],
            &["nhar", "għal"],
        ),
        Lang::Nl => row(&[], &["morgen"], &["overmorgen"], &[], &["op", "voor"]),
        Lang::Pl => row(
            &["dzisiaj"],
            &["jutro"],
            &["pojutrze"],
            &[(0, "niedzielę"), (3, "środę"), (6, "sobotę")],
            &["w", "we", "na"],
        ),
        Lang::Pt => row(
            &[],
            &["amanhã"],
            &["depois de amanhã"],
            &[
                (1, "segunda"),
                (2, "terça"),
                (3, "quarta"),
                (4, "quinta"),
                (5, "sexta"),
            ],
            &["na", "no", "de", "para"],
        ),
        Lang::Ro => row(
            &["astăzi"],
            &["mâine"],
            &["poimâine"],
            &[
                (0, "duminica"),
                (1, "lunea"),
                (2, "marțea"),
                (3, "miercurea"),
                (4, "joia"),
                (5, "vinerea"),
                (6, "sâmbăta"),
            ],
            &["pe", "de", "pentru"],
        ),
        Lang::Sk => row(
            &[],
            &["zajtra"],
            &["pozajtra"],
            &[(0, "nedeľu"), (3, "stredu"), (6, "sobotu")],
            &["v", "vo", "na", "pre"],
        ),
        Lang::Sl => row(
            &[],
            &["jutri"],
            &["pojutrišnjem"],
            &[(0, "nedeljo"), (3, "sredo"), (6, "soboto")],
            &["v", "za"],
        ),
        Lang::Sv => row(
            &["idag"],
            &["i morgon", "imorgon"],
            &["i övermorgon", "övermorgon"],
            &[],
            &["på", "för"],
        ),
    }
}

/// The day named by `folded`, a folded text, in `lang`.
fn day_in(lang: Lang, folded: &str) -> Option<When> {
    let words = of(lang);
    let m = lang.messages();
    let exact = |text: &str| {
        let is = |word: &&str| fold(word) == text;
        if is(&m.today) || words.today.iter().any(is) {
            return Some(When::Offset(0));
        }
        if words.tomorrow.iter().any(is) {
            return Some(When::Offset(1));
        }
        if words.after_tomorrow.iter().any(is) {
            return Some(When::Offset(2));
        }
        (0..)
            .zip(m.weekdays.iter())
            .chain(words.weekdays.iter().map(|(day, word)| (*day, word)))
            .find_map(|(day, word)| is(word).then_some(When::Weekday(day)))
    };
    exact(folded).or_else(|| {
        words.prepositions.iter().find_map(|p| {
            let rest = folded.strip_prefix(&fold(p))?.strip_prefix(' ')?;
            exact(rest)
        })
    })
}

/// The day named by the whole of `text`: in the active language, in English
/// or in Italian (whose `meteo` is a keyword of other languages too).
fn day(text: &str) -> Option<When> {
    let folded = fold(text);
    [i18n::lang(), Lang::En, Lang::It]
        .into_iter()
        .find_map(|lang| day_in(lang, &folded))
}

/// `text` without the day at its end or start, and that day.
pub(super) fn split_day(text: &str) -> (&str, Option<When>) {
    let text = text.trim().trim_end_matches('?').trim_end();
    if let Some(when) = day(text) {
        return ("", Some(when));
    }
    let spaces = || text.match_indices(char::is_whitespace).map(|(i, _)| i);
    // The longest match first: "pasado mañana" before "mañana".
    let folded = fold(text);
    if !PLACES.iter().any(|p| folded.ends_with(p))
        && let Some((i, when)) = spaces().find_map(|i| Some((i, day(&text[i..])?)))
    {
        let rest = text[..i].trim_end_matches(|c: char| c == ',' || c.is_whitespace());
        return (rest, Some(when));
    }
    if let Some((i, when)) = spaces().rev().find_map(|i| Some((i, day(&text[..i])?))) {
        return (text[i..].trim_start(), Some(when));
    }
    (text, None)
}

#[cfg(test)]
mod tests {
    use super::super::parse_query;
    use super::*;
    use crate::i18n::scoped;

    fn ask(lang: Lang, raw: &str) -> Option<(Option<String>, Option<When>)> {
        let _lang = scoped(lang);
        parse_query(raw).map(|q| (q.place, q.when))
    }

    #[test]
    fn every_language() {
        for lang in Lang::ALL {
            let m = lang.messages();
            let keyword = m.weather_prefixes[0].0;
            let words = of(lang);
            let days = (0..)
                .zip(m.weekdays.iter())
                .chain(words.weekdays.iter().map(|(d, w)| (*d, w)))
                .map(|(d, w)| (*w, When::Weekday(d)))
                .chain([(m.today, When::Offset(0))])
                .chain(words.today.iter().map(|w| (*w, When::Offset(0))))
                .chain(words.tomorrow.iter().map(|w| (*w, When::Offset(1))))
                .chain(words.after_tomorrow.iter().map(|w| (*w, When::Offset(2))));
            for (word, when) in days {
                let oslo = Some((Some("Oslo".to_owned()), Some(when)));
                for word in [word.to_owned(), fold(word)] {
                    let raw = format!("{keyword} {word}");
                    assert_eq!(ask(lang, &raw), Some((None, Some(when))), "{raw}");
                    let raw = format!("{keyword} Oslo {word}");
                    assert_eq!(ask(lang, &raw), oslo, "{raw}");
                    let raw = format!("{keyword} {word} Oslo");
                    assert_eq!(ask(lang, &raw), oslo, "{raw}");
                }
            }
        }
    }

    #[test]
    fn phrases() {
        let at = |place: &str, when| Some((Some(place.to_owned()), Some(when)));
        let friday = When::Weekday(5);
        assert_eq!(
            ask(Lang::De, "Wetter morgen"),
            Some((None, Some(When::Offset(1))))
        );
        assert_eq!(
            ask(Lang::De, "Wetter in Berlin am Freitag?"),
            at("Berlin", friday)
        );
        assert_eq!(
            ask(Lang::Fr, "météo demain"),
            Some((None, Some(When::Offset(1))))
        );
        assert_eq!(ask(Lang::Fr, "météo à Paris vendredi"), at("Paris", friday));
        assert_eq!(
            ask(Lang::Pl, "pogoda w piątek w Krakowie"),
            at("Krakowie", friday)
        );
        assert_eq!(
            ask(Lang::It, "tempo domani"),
            Some((None, Some(When::Offset(1))))
        );
        assert_eq!(
            ask(Lang::Fr, "meteo Roma, domani"),
            at("Roma", When::Offset(1))
        );
        assert_eq!(
            ask(Lang::Es, "el tiempo en Santo Domingo"),
            Some((Some("Santo Domingo".to_owned()), None))
        );
        assert_eq!(
            ask(Lang::Es, "el tiempo en Santo Domingo el domingo"),
            at("Santo Domingo", When::Weekday(0))
        );
    }
}
