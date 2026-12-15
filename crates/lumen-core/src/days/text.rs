//! Words of the day counter, in the languages that have them.
//!
//! Kept next to the feature, like the other keyword tables. Phrases are
//! lower case; heads and links are tried longest first, and a link that
//! ends with an apostrophe (`all'`) is elided onto the date.

use crate::i18n::{self, Lang};

/// The day counter's words in one language.
#[derive(Debug)]
pub struct DaysText {
    /// Heading in the keyword reference ("Giorni a una data").
    pub section: &'static str,
    /// Label of the "until" phrases in the keyword reference.
    pub until_label: &'static str,
    /// Label of the "since" phrases in the keyword reference.
    pub since_label: &'static str,
    /// Label of the named days in the keyword reference ("Festività").
    pub holidays_label: &'static str,
    /// Words that start a question about days ("quanti giorni", "days").
    pub until_heads: &'static [&'static str],
    /// Words between the head and a date to come ("al", "until").
    pub until_links: &'static [&'static str],
    pub since_heads: &'static [&'static str],
    /// Words between the head and a past date ("dal", "since").
    pub since_links: &'static [&'static str],
    /// Words ignored inside the date ("the", "of", "de").
    pub fillers: &'static [&'static str],
    /// The names of each month; the first is shown.
    pub months: [&'static [&'static str]; 12],
    /// Named days: words, month, day ("natale", 12, 25).
    pub holidays: &'static [(&'static str, i8, i8)],
    /// "giorno", "giorni".
    pub day_one: &'static str,
    pub day_other: &'static str,
    /// "{} fa": a date of the past when one to come was asked.
    pub ago: &'static str,
    /// "tra {}": a date to come when a past one was asked.
    pub ahead: &'static str,
    /// "Giorni a {}", "Giorni da {}": the question, with the date.
    pub until_title: &'static str,
    pub since_title: &'static str,
    /// Lower-case weekday names in the shown date.
    pub lowercase_weekday: bool,
    /// The shown date: `{w}` weekday, `{d}` day, `{m}` month, `{y}` year.
    pub date: &'static str,
}

/// The text of the active language, or English if it has none.
pub fn text() -> &'static DaysText {
    of(i18n::lang()).unwrap_or(&EN)
}

/// The day counter's words in `lang`, if they were written.
pub const fn of(lang: Lang) -> Option<&'static DaysText> {
    match lang {
        Lang::En => Some(&EN),
        Lang::It => Some(&IT),
        Lang::De => Some(&DE),
        Lang::Fr => Some(&FR),
        Lang::Es => Some(&ES),
        Lang::Pt => Some(&PT),
        _ => None,
    }
}

const EN: DaysText = DaysText {
    section: "Days to a date",
    until_label: "Days until",
    since_label: "Days since",
    holidays_label: "Named days",
    until_heads: &["how many days left", "how many days", "days left", "days"],
    until_links: &["until", "till", "til", "to", "before"],
    since_heads: &["how many days have passed", "how many days", "days"],
    since_links: &["since"],
    fillers: &["the", "of"],
    months: [
        &["January", "jan"],
        &["February", "feb"],
        &["March", "mar"],
        &["April", "apr"],
        &["May"],
        &["June", "jun"],
        &["July", "jul"],
        &["August", "aug"],
        &["September", "sep", "sept"],
        &["October", "oct"],
        &["November", "nov"],
        &["December", "dec"],
    ],
    holidays: &[
        ("christmas", 12, 25),
        ("xmas", 12, 25),
        ("christmas eve", 12, 24),
        ("new year", 1, 1),
        ("new year's day", 1, 1),
        ("new year's eve", 12, 31),
        ("halloween", 10, 31),
        ("valentine's day", 2, 14),
    ],
    day_one: "day",
    day_other: "days",
    ago: "{} ago",
    ahead: "in {}",
    until_title: "Days until {}",
    since_title: "Days since {}",
    lowercase_weekday: false,
    date: "{w}, {d} {m} {y}",
};

const IT: DaysText = DaysText {
    section: "Giorni a una data",
    until_label: "Giorni mancanti",
    since_label: "Giorni passati",
    holidays_label: "Festività",
    until_heads: &[
        "quanti giorni mancano",
        "quanti giorni",
        "giorni che mancano",
        "giorni mancanti",
        "giorni",
    ],
    until_links: &[
        "fino al",
        "fino alla",
        "fino all'",
        "fino a",
        "al",
        "alla",
        "allo",
        "all'",
        "ai",
        "a",
    ],
    since_heads: &[
        "quanti giorni sono passati",
        "quanti giorni",
        "giorni passati",
        "giorni trascorsi",
        "giorni",
    ],
    since_links: &["dal", "dalla", "dallo", "dall'", "da"],
    fillers: &["il", "lo", "l'"],
    months: [
        &["gennaio", "gen"],
        &["febbraio", "feb"],
        &["marzo", "mar"],
        &["aprile", "apr"],
        &["maggio", "mag"],
        &["giugno", "giu"],
        &["luglio", "lug"],
        &["agosto", "ago"],
        &["settembre", "set", "sett"],
        &["ottobre", "ott"],
        &["novembre", "nov"],
        &["dicembre", "dic"],
    ],
    holidays: &[
        ("natale", 12, 25),
        ("vigilia di natale", 12, 24),
        ("santo stefano", 12, 26),
        ("capodanno", 1, 1),
        ("san silvestro", 12, 31),
        ("epifania", 1, 6),
        ("befana", 1, 6),
        ("ferragosto", 8, 15),
        ("san valentino", 2, 14),
        ("halloween", 10, 31),
    ],
    day_one: "giorno",
    day_other: "giorni",
    ago: "{} fa",
    ahead: "tra {}",
    until_title: "Giorni a {}",
    since_title: "Giorni da {}",
    lowercase_weekday: true,
    date: "{w} {d} {m} {y}",
};

const DE: DaysText = DaysText {
    section: "Tage bis zu einem Datum",
    until_label: "Tage bis",
    since_label: "Tage seit",
    holidays_label: "Feiertage",
    until_heads: &["wie viele tage noch", "wie viele tage", "tage noch", "tage"],
    until_links: &["bis zum", "bis zur", "bis"],
    since_heads: &["wie viele tage", "tage"],
    since_links: &["seit dem", "seit"],
    fillers: &["den", "dem", "der"],
    months: [
        &["Januar", "jan", "jänner"],
        &["Februar", "feb"],
        &["März", "mär", "mrz", "maerz"],
        &["April", "apr"],
        &["Mai"],
        &["Juni", "jun"],
        &["Juli", "jul"],
        &["August", "aug"],
        &["September", "sep", "sept"],
        &["Oktober", "okt"],
        &["November", "nov"],
        &["Dezember", "dez"],
    ],
    holidays: &[
        ("weihnachten", 12, 25),
        ("heiligabend", 12, 24),
        ("silvester", 12, 31),
        ("neujahr", 1, 1),
    ],
    day_one: "Tag",
    day_other: "Tage",
    ago: "vor {}",
    ahead: "in {}",
    until_title: "Tage bis {}",
    since_title: "Tage seit {}",
    lowercase_weekday: false,
    date: "{w}, {d}. {m} {y}",
};

const FR: DaysText = DaysText {
    section: "Jours jusqu'à une date",
    until_label: "Jours jusqu'à",
    since_label: "Jours depuis",
    holidays_label: "Fêtes",
    until_heads: &["combien de jours reste-t-il", "combien de jours", "jours"],
    until_links: &["jusqu'au", "jusqu'à", "avant le", "avant", "au"],
    since_heads: &["combien de jours", "jours"],
    since_links: &["depuis le", "depuis"],
    fillers: &["le", "l'"],
    months: [
        &["janvier", "janv", "jan"],
        &["février", "fevrier", "févr", "fevr", "fév", "fev"],
        &["mars", "mar"],
        &["avril", "avr"],
        &["mai"],
        &["juin"],
        &["juillet", "juil"],
        &["août", "aout"],
        &["septembre", "sept", "sep"],
        &["octobre", "oct"],
        &["novembre", "nov"],
        &["décembre", "decembre", "déc", "dec"],
    ],
    holidays: &[
        ("noël", 12, 25),
        ("noel", 12, 25),
        ("nouvel an", 1, 1),
        ("saint-sylvestre", 12, 31),
    ],
    day_one: "jour",
    day_other: "jours",
    ago: "il y a {}",
    ahead: "dans {}",
    until_title: "Jours jusqu'au {}",
    since_title: "Jours depuis le {}",
    lowercase_weekday: true,
    date: "{w} {d} {m} {y}",
};

const ES: DaysText = DaysText {
    section: "Días hasta una fecha",
    until_label: "Días hasta",
    since_label: "Días desde",
    holidays_label: "Fiestas",
    until_heads: &[
        "cuántos días faltan",
        "cuantos dias faltan",
        "cuántos días",
        "cuantos dias",
        "días",
        "dias",
    ],
    until_links: &["para el", "para", "hasta el", "hasta"],
    since_heads: &["cuántos días", "cuantos dias", "días", "dias"],
    since_links: &["desde el", "desde"],
    fillers: &["el", "de", "del"],
    months: [
        &["enero", "ene"],
        &["febrero", "feb"],
        &["marzo", "mar"],
        &["abril", "abr"],
        &["mayo", "may"],
        &["junio", "jun"],
        &["julio", "jul"],
        &["agosto", "ago"],
        &["septiembre", "setiembre", "sep", "sept"],
        &["octubre", "oct"],
        &["noviembre", "nov"],
        &["diciembre", "dic"],
    ],
    holidays: &[
        ("navidad", 12, 25),
        ("nochebuena", 12, 24),
        ("nochevieja", 12, 31),
        ("año nuevo", 1, 1),
        ("reyes", 1, 6),
    ],
    day_one: "día",
    day_other: "días",
    ago: "hace {}",
    ahead: "dentro de {}",
    until_title: "Días hasta el {}",
    since_title: "Días desde el {}",
    lowercase_weekday: true,
    date: "{w} {d} de {m} de {y}",
};

const PT: DaysText = DaysText {
    section: "Dias até uma data",
    until_label: "Dias até",
    since_label: "Dias desde",
    holidays_label: "Feriados",
    until_heads: &["quantos dias faltam", "quantos dias", "dias"],
    until_links: &["para o", "para", "até o", "até ao", "até"],
    since_heads: &["quantos dias", "dias"],
    since_links: &["desde o", "desde"],
    fillers: &["o", "de", "do"],
    months: [
        &["janeiro", "jan"],
        &["fevereiro", "fev"],
        &["março", "marco", "mar"],
        &["abril", "abr"],
        &["maio", "mai"],
        &["junho", "jun"],
        &["julho", "jul"],
        &["agosto", "ago"],
        &["setembro", "set"],
        &["outubro", "out"],
        &["novembro", "nov"],
        &["dezembro", "dez"],
    ],
    holidays: &[
        ("natal", 12, 25),
        ("véspera de natal", 12, 24),
        ("ano novo", 1, 1),
        ("réveillon", 12, 31),
    ],
    day_one: "dia",
    day_other: "dias",
    ago: "há {}",
    ahead: "daqui a {}",
    until_title: "Dias até {}",
    since_title: "Dias desde {}",
    lowercase_weekday: true,
    date: "{w}, {d} de {m} de {y}",
};
