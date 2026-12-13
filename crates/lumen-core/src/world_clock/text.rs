//! Text and trigger keywords of the world clock, in every language.
//!
//! Kept next to the feature (like the unit names of the converter) so that
//! a missing language is a compile error in one place. Keywords are lower
//! case and listed longest first, so `ora locale` wins over `ora`.

use crate::i18n::{self, Lang};

/// The world clock's text in one language.
#[derive(Debug)]
pub struct ClockText {
    /// Section of the extra rows ("Ora del mondo").
    pub section: &'static str,
    /// Name of the system zone ("Ora locale").
    pub local_time: &'static str,
    pub today: &'static str,
    pub tomorrow: &'static str,
    pub yesterday: &'static str,
    /// "{} avanti": the clock there is ahead of the one here.
    pub ahead: &'static str,
    /// "{} indietro".
    pub behind: &'static str,
    pub same_time: &'static str,
    /// Label of the local time in the panel ("Qui").
    pub here: &'static str,
    /// Symbols of hours and minutes ("8 h 30 min").
    pub hours: &'static str,
    pub minutes: &'static str,
    /// Words that start a question; the place, if any, follows.
    pub prefixes: &'static [&'static str],
    /// Words that end a question ("Tokyo time").
    pub suffixes: &'static [&'static str],
    /// Words between the keyword and the place ("ora a Tokyo"). One that
    /// ends with an apostrophe is elided onto the place.
    pub prepositions: &'static [&'static str],
}

/// The text of the active language.
pub fn text() -> &'static ClockText {
    of(i18n::lang())
}

/// The keywords to try: the active language, then English.
pub(super) fn keyword_texts() -> impl Iterator<Item = &'static ClockText> {
    let active = i18n::lang();
    std::iter::once(of(active)).chain((active != Lang::En).then(|| of(Lang::En)))
}

pub fn of(lang: Lang) -> &'static ClockText {
    match lang {
        Lang::Bg => &BG,
        Lang::Cs => &CS,
        Lang::Da => &DA,
        Lang::De => &DE,
        Lang::El => &EL,
        Lang::En => &EN,
        Lang::Es => &ES,
        Lang::Et => &ET,
        Lang::Fi => &FI,
        Lang::Fr => &FR,
        Lang::Ga => &GA,
        Lang::Hr => &HR,
        Lang::Hu => &HU,
        Lang::It => &IT,
        Lang::Lt => &LT,
        Lang::Lv => &LV,
        Lang::Mt => &MT,
        Lang::Nl => &NL,
        Lang::Pl => &PL,
        Lang::Pt => &PT,
        Lang::Ro => &RO,
        Lang::Sk => &SK,
        Lang::Sl => &SL,
        Lang::Sv => &SV,
    }
}

const BG: ClockText = ClockText {
    section: "Световно време",
    local_time: "Местно време",
    today: "Днес",
    tomorrow: "Утре",
    yesterday: "Вчера",
    ahead: "{} напред",
    behind: "{} назад",
    same_time: "Същият час",
    here: "Тук",
    hours: "ч",
    minutes: "мин",
    prefixes: &[
        "колко е часът",
        "колко е часа",
        "местно време",
        "часова зона",
        "часът",
        "час",
    ],
    suffixes: &[],
    prepositions: &["във", "в"],
};

const CS: ClockText = ClockText {
    section: "Světový čas",
    local_time: "Místní čas",
    today: "Dnes",
    tomorrow: "Zítra",
    yesterday: "Včera",
    ahead: "o {} napřed",
    behind: "o {} pozadu",
    same_time: "Stejný čas",
    here: "Zde",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "kolik je hodin",
        "místní čas",
        "mistni cas",
        "časové pásmo",
        "čas",
        "cas",
    ],
    suffixes: &["čas"],
    prepositions: &["ve", "v", "na"],
};

const DA: ClockText = ClockText {
    section: "Verdensur",
    local_time: "Lokal tid",
    today: "I dag",
    tomorrow: "I morgen",
    yesterday: "I går",
    ahead: "{} foran",
    behind: "{} bagud",
    same_time: "Samme tid",
    here: "Her",
    hours: "t",
    minutes: "min",
    prefixes: &["hvad er klokken", "klokken", "lokal tid", "tidszone", "tid"],
    suffixes: &["tid"],
    prepositions: &["i", "på"],
};

const DE: ClockText = ClockText {
    section: "Weltzeit",
    local_time: "Ortszeit",
    today: "Heute",
    tomorrow: "Morgen",
    yesterday: "Gestern",
    ahead: "{} voraus",
    behind: "{} zurück",
    same_time: "Gleiche Uhrzeit",
    here: "Hier",
    hours: "Std.",
    minutes: "Min.",
    prefixes: &[
        "wie spät ist es",
        "wie spaet ist es",
        "uhrzeit",
        "ortszeit",
        "zeitzone",
        "zeit",
    ],
    suffixes: &["uhrzeit", "zeit"],
    prepositions: &["in", "von", "für", "fuer"],
};

const EL: ClockText = ClockText {
    section: "Παγκόσμιο ρολόι",
    local_time: "Τοπική ώρα",
    today: "Σήμερα",
    tomorrow: "Αύριο",
    yesterday: "Χθες",
    ahead: "{} μπροστά",
    behind: "{} πίσω",
    same_time: "Ίδια ώρα",
    here: "Εδώ",
    hours: "ώ.",
    minutes: "λ.",
    prefixes: &[
        "τι ώρα είναι",
        "τι ωρα ειναι",
        "τοπική ώρα",
        "τοπικη ωρα",
        "ζώνη ώρας",
        "ώρα",
        "ωρα",
    ],
    suffixes: &["ώρα", "ωρα"],
    prepositions: &["στην", "στη", "στον", "στο", "σε"],
};

const EN: ClockText = ClockText {
    section: "World clock",
    local_time: "Local time",
    today: "Today",
    tomorrow: "Tomorrow",
    yesterday: "Yesterday",
    ahead: "{} ahead",
    behind: "{} behind",
    same_time: "Same time",
    here: "Here",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "what time is it",
        "what's the time",
        "current time",
        "local time",
        "time zone",
        "time",
    ],
    suffixes: &["local time", "time"],
    prepositions: &["in", "at", "for", "of"],
};

const ES: ClockText = ClockText {
    section: "Reloj mundial",
    local_time: "Hora local",
    today: "Hoy",
    tomorrow: "Mañana",
    yesterday: "Ayer",
    ahead: "{} más",
    behind: "{} menos",
    same_time: "Misma hora",
    here: "Aquí",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "qué hora es",
        "que hora es",
        "hora local",
        "zona horaria",
        "hora",
    ],
    suffixes: &[],
    prepositions: &["en", "de", "a"],
};

const ET: ClockText = ClockText {
    section: "Maailmakell",
    local_time: "Kohalik aeg",
    today: "Täna",
    tomorrow: "Homme",
    yesterday: "Eile",
    ahead: "{} ees",
    behind: "{} taga",
    same_time: "Sama aeg",
    here: "Siin",
    hours: "h",
    minutes: "min",
    prefixes: &["mis kell on", "kohalik aeg", "ajavöönd", "kell", "aeg"],
    suffixes: &["aeg", "kell"],
    prepositions: &[],
};

const FI: ClockText = ClockText {
    section: "Maailmankello",
    local_time: "Paikallinen aika",
    today: "Tänään",
    tomorrow: "Huomenna",
    yesterday: "Eilen",
    ahead: "{} edellä",
    behind: "{} jäljessä",
    same_time: "Sama aika",
    here: "Täällä",
    hours: "t",
    minutes: "min",
    prefixes: &[
        "paljonko kello on",
        "mitä kello on",
        "paikallinen aika",
        "aikavyöhyke",
        "kello",
        "aika",
    ],
    suffixes: &["aika", "kello"],
    prepositions: &[],
};

const FR: ClockText = ClockText {
    section: "Horloge mondiale",
    local_time: "Heure locale",
    today: "Aujourd’hui",
    tomorrow: "Demain",
    yesterday: "Hier",
    ahead: "{} d’avance",
    behind: "{} de retard",
    same_time: "Même heure",
    here: "Ici",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "quelle heure est-il",
        "quelle heure",
        "heure locale",
        "fuseau horaire",
        "heure",
    ],
    suffixes: &[],
    prepositions: &["à", "a", "au", "aux", "en", "de", "du", "pour"],
};

const GA: ClockText = ClockText {
    section: "Clog domhanda",
    local_time: "Am áitiúil",
    today: "Inniu",
    tomorrow: "Amárach",
    yesterday: "Inné",
    ahead: "{} chun tosaigh",
    behind: "{} taobh thiar",
    same_time: "An t-am céanna",
    here: "Anseo",
    hours: "u",
    minutes: "nóim",
    prefixes: &[
        "cén t-am é",
        "cen t-am e",
        "am áitiúil",
        "crios ama",
        "an t-am",
        "am",
    ],
    suffixes: &[],
    prepositions: &["i", "in", "ag"],
};

const HR: ClockText = ClockText {
    section: "Svjetsko vrijeme",
    local_time: "Lokalno vrijeme",
    today: "Danas",
    tomorrow: "Sutra",
    yesterday: "Jučer",
    ahead: "{} naprijed",
    behind: "{} unatrag",
    same_time: "Isto vrijeme",
    here: "Ovdje",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "koliko je sati",
        "lokalno vrijeme",
        "točno vrijeme",
        "vremenska zona",
        "sati",
        "sat",
    ],
    suffixes: &[],
    prepositions: &["u", "na"],
};

const HU: ClockText = ClockText {
    section: "Világóra",
    local_time: "Helyi idő",
    today: "Ma",
    tomorrow: "Holnap",
    yesterday: "Tegnap",
    ahead: "{} előrébb",
    behind: "{} hátrébb",
    same_time: "Azonos idő",
    here: "Itt",
    hours: "ó",
    minutes: "p",
    prefixes: &[
        "hány óra van",
        "hany ora van",
        "helyi idő",
        "pontos idő",
        "időzóna",
        "idő",
        "ido",
    ],
    suffixes: &["idő", "ido"],
    prepositions: &[],
};

const IT: ClockText = ClockText {
    section: "Ora del mondo",
    local_time: "Ora locale",
    today: "Oggi",
    tomorrow: "Domani",
    yesterday: "Ieri",
    ahead: "{} avanti",
    behind: "{} indietro",
    same_time: "Stessa ora",
    here: "Qui",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "che ore sono",
        "che ora è",
        "che ora e",
        "ora esatta",
        "ora locale",
        "fuso orario",
        "orario",
        "ora",
    ],
    suffixes: &["ora locale"],
    prepositions: &["a", "ad", "in", "di", "del", "della", "per"],
};

const LT: ClockText = ClockText {
    section: "Pasaulio laikas",
    local_time: "Vietos laikas",
    today: "Šiandien",
    tomorrow: "Rytoj",
    yesterday: "Vakar",
    ahead: "{} į priekį",
    behind: "{} atgal",
    same_time: "Tas pats laikas",
    here: "Čia",
    hours: "val.",
    minutes: "min",
    prefixes: &[
        "kiek valandų",
        "kiek valandu",
        "vietos laikas",
        "laiko juosta",
        "laikas",
    ],
    suffixes: &["laikas"],
    prepositions: &[],
};

const LV: ClockText = ClockText {
    section: "Pasaules pulkstenis",
    local_time: "Vietējais laiks",
    today: "Šodien",
    tomorrow: "Rīt",
    yesterday: "Vakar",
    ahead: "{} uz priekšu",
    behind: "{} atpakaļ",
    same_time: "Tas pats laiks",
    here: "Šeit",
    hours: "st.",
    minutes: "min",
    prefixes: &[
        "cik ir pulkstenis",
        "cik pulkstenis",
        "vietējais laiks",
        "vietejais laiks",
        "laika josla",
        "pulkstenis",
    ],
    suffixes: &["pulkstenis"],
    prepositions: &[],
};

const MT: ClockText = ClockText {
    section: "Arloġġ dinji",
    local_time: "Ħin lokali",
    today: "Illum",
    tomorrow: "Għada",
    yesterday: "Ilbieraħ",
    ahead: "{} ’il quddiem",
    behind: "{} lura",
    same_time: "L-istess ħin",
    here: "Hawn",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "x'ħin hu",
        "x'hin hu",
        "ħin lokali",
        "hin lokali",
        "żona tal-ħin",
        "il-ħin",
        "il-hin",
        "ħin",
        "hin",
    ],
    suffixes: &[],
    prepositions: &["fi", "f'", "f’"],
};

const NL: ClockText = ClockText {
    section: "Wereldklok",
    local_time: "Lokale tijd",
    today: "Vandaag",
    tomorrow: "Morgen",
    yesterday: "Gisteren",
    ahead: "{} voor",
    behind: "{} achter",
    same_time: "Zelfde tijd",
    here: "Hier",
    hours: "u",
    minutes: "min",
    prefixes: &["hoe laat is het", "lokale tijd", "tijdzone", "tijd"],
    suffixes: &["tijd"],
    prepositions: &["in", "te"],
};

const PL: ClockText = ClockText {
    section: "Zegar światowy",
    local_time: "Czas lokalny",
    today: "Dziś",
    tomorrow: "Jutro",
    yesterday: "Wczoraj",
    ahead: "{} do przodu",
    behind: "{} do tyłu",
    same_time: "Ta sama godzina",
    here: "Tutaj",
    hours: "godz.",
    minutes: "min",
    prefixes: &[
        "która godzina",
        "ktora godzina",
        "czas lokalny",
        "strefa czasowa",
        "godzina",
        "czas",
    ],
    suffixes: &["czas"],
    prepositions: &["we", "w", "na"],
};

const PT: ClockText = ClockText {
    section: "Relógio mundial",
    local_time: "Hora local",
    today: "Hoje",
    tomorrow: "Amanhã",
    yesterday: "Ontem",
    ahead: "{} à frente",
    behind: "{} atrás",
    same_time: "Mesma hora",
    here: "Aqui",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "que horas são",
        "que horas sao",
        "hora local",
        "fuso horário",
        "fuso horario",
        "horas",
        "hora",
    ],
    suffixes: &[],
    prepositions: &["em", "no", "na", "de", "do", "da"],
};

const RO: ClockText = ClockText {
    section: "Ceas mondial",
    local_time: "Ora locală",
    today: "Astăzi",
    tomorrow: "Mâine",
    yesterday: "Ieri",
    ahead: "cu {} înainte",
    behind: "cu {} în urmă",
    same_time: "Aceeași oră",
    here: "Aici",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "cât e ceasul",
        "cat e ceasul",
        "ce oră este",
        "ce ora este",
        "ora locală",
        "ora locala",
        "fus orar",
        "ora",
    ],
    suffixes: &[],
    prepositions: &["în", "in", "la", "din"],
};

const SK: ClockText = ClockText {
    section: "Svetový čas",
    local_time: "Miestny čas",
    today: "Dnes",
    tomorrow: "Zajtra",
    yesterday: "Včera",
    ahead: "o {} vpred",
    behind: "o {} vzad",
    same_time: "Rovnaký čas",
    here: "Tu",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "koľko je hodín",
        "kolko je hodin",
        "miestny čas",
        "časové pásmo",
        "čas",
        "cas",
    ],
    suffixes: &["čas"],
    prepositions: &["vo", "v", "na"],
};

const SL: ClockText = ClockText {
    section: "Svetovna ura",
    local_time: "Lokalni čas",
    today: "Danes",
    tomorrow: "Jutri",
    yesterday: "Včeraj",
    ahead: "{} naprej",
    behind: "{} nazaj",
    same_time: "Enak čas",
    here: "Tukaj",
    hours: "h",
    minutes: "min",
    prefixes: &[
        "koliko je ura",
        "lokalni čas",
        "časovni pas",
        "ura",
        "čas",
        "cas",
    ],
    suffixes: &["čas"],
    prepositions: &["v", "na"],
};

const SV: ClockText = ClockText {
    section: "Världsklocka",
    local_time: "Lokal tid",
    today: "I dag",
    tomorrow: "I morgon",
    yesterday: "I går",
    ahead: "{} före",
    behind: "{} efter",
    same_time: "Samma tid",
    here: "Här",
    hours: "tim",
    minutes: "min",
    prefixes: &[
        "vad är klockan",
        "vad ar klockan",
        "klockan",
        "lokal tid",
        "tidszon",
        "tid",
    ],
    suffixes: &["tid"],
    prepositions: &["i", "på"],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_formed() {
        for lang in Lang::ALL {
            let t = of(lang);
            for template in [t.ahead, t.behind] {
                assert_eq!(template.matches("{}").count(), 1, "{lang:?}: {template}");
            }
            assert!(!t.prefixes.is_empty(), "{lang:?}");
            for word in t.prefixes.iter().chain(t.suffixes).chain(t.prepositions) {
                assert_eq!(*word, word.to_lowercase(), "{lang:?}");
            }
            // A longer keyword must come before the shorter one it starts with.
            for (i, a) in t.prefixes.iter().enumerate() {
                for b in &t.prefixes[..i] {
                    assert!(!a.starts_with(&format!("{b} ")), "{lang:?}: {b} before {a}");
                }
            }
        }
    }

    /// The world clock must not steal the weather questions.
    #[test]
    fn no_clash_with_weather() {
        for lang in Lang::ALL {
            let weather = lang.messages().weather_prefixes;
            for prefix in of(lang).prefixes {
                assert!(
                    weather.iter().all(|(w, _)| w != prefix),
                    "{lang:?}: {prefix}"
                );
            }
        }
    }
}
