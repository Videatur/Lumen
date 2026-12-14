//! Words of the date filters, in every language.
//!
//! Kept next to the feature (like the notes) so that a missing language is
//! a compile error in one place. Phrases are written as they are shown;
//! they are compared without case, and the first phrase of a period is its
//! name on the tag.

use crate::i18n::{self, Lang};

/// The date filters' words in one language.
#[derive(Debug)]
pub struct DateText {
    /// Heading in the keyword reference ("File per data").
    pub section: &'static str,
    /// Label of [`Self::markers`] in the keyword reference.
    pub files: &'static str,
    /// The phrases of each [`super::Period`], in [`super::Period::ALL`] order.
    pub periods: [&'static [&'static str]; 8],
    /// Words that may join the text and the date ("fattura **di** ieri").
    pub connectors: &'static [&'static str],
    /// Words that say the search is about files ("file", "modificati").
    pub markers: &'static [&'static str],
}

/// The text of the active language.
pub fn text() -> &'static DateText {
    of(i18n::lang())
}

/// The date filters' words in `lang`.
pub fn of(lang: Lang) -> &'static DateText {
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

const BG: DateText = DateText {
    section: "Файлове по дата",
    files: "Думи за файлове",
    periods: [
        &["Днес", "днешни", "днешните"],
        &["Вчера", "вчерашни", "вчерашните"],
        &["Тази седмица"],
        &["Миналата седмица", "предната седмица"],
        &["Този месец"],
        &["Миналия месец", "миналият месец", "предния месец"],
        &["Тази година"],
        &["Миналата година", "предната година", "миналогодишни"],
    ],
    connectors: &["от"],
    markers: &[
        "файл",
        "файлове",
        "файловете",
        "променени",
        "променените",
        "редактирани",
    ],
};

const CS: DateText = DateText {
    section: "Soubory podle data",
    files: "Slova pro soubory",
    periods: [
        &["Dnes", "dnešní"],
        &["Včera", "včerejší"],
        &["Tento týden", "tohoto týdne", "tenhle týden"],
        &["Minulý týden", "minulého týdne", "minulém týdnu"],
        &["Tento měsíc", "tohoto měsíce"],
        &["Minulý měsíc", "minulého měsíce"],
        &["Letos", "tento rok", "tohoto roku", "letošní"],
        &["Loni", "vloni", "minulý rok", "minulého roku", "loňské"],
    ],
    connectors: &["z", "ze", "od"],
    markers: &["soubor", "soubory", "souborů", "změněné", "upravené"],
};

const DA: DateText = DateText {
    section: "Filer efter dato",
    files: "Ord for filer",
    periods: [
        &["I dag", "idag", "dagens"],
        &["I går", "igår", "gårsdagens"],
        &["Denne uge", "i denne uge", "den her uge"],
        &["Sidste uge", "i sidste uge", "forrige uge"],
        &["Denne måned", "i denne måned"],
        &["Sidste måned", "i sidste måned", "forrige måned"],
        &["I år", "dette år"],
        &["Sidste år", "i fjor", "forrige år"],
    ],
    connectors: &["fra"],
    markers: &["fil", "filer", "filerne", "ændret", "ændrede"],
};

const DE: DateText = DateText {
    section: "Dateien nach Datum",
    files: "Wörter für Dateien",
    periods: [
        &["Heute", "heutige", "heutigen"],
        &["Gestern", "gestrige", "gestrigen"],
        &["Diese Woche", "dieser Woche"],
        &[
            "Letzte Woche",
            "letzter Woche",
            "vorige Woche",
            "voriger Woche",
            "vergangene Woche",
            "vergangener Woche",
        ],
        &[
            "Diesen Monat",
            "dieser Monat",
            "diesem Monat",
            "dieses Monats",
        ],
        &[
            "Letzten Monat",
            "letzter Monat",
            "letztem Monat",
            "vorigen Monat",
            "vorigem Monat",
            "letzten Monats",
            "vergangenen Monat",
        ],
        &["Dieses Jahr", "diesem Jahr", "dieses Jahres"],
        &[
            "Letztes Jahr",
            "letztem Jahr",
            "voriges Jahr",
            "vorigem Jahr",
            "letzten Jahres",
            "vergangenes Jahr",
            "vergangenen Jahr",
        ],
    ],
    connectors: &["von", "vom", "aus", "im", "in", "der", "des"],
    markers: &[
        "Datei",
        "Dateien",
        "geändert",
        "geänderte",
        "bearbeitet",
        "bearbeitete",
    ],
};

const EL: DateText = DateText {
    section: "Αρχεία κατά ημερομηνία",
    files: "Λέξεις για αρχεία",
    periods: [
        &["Σήμερα", "σημερα", "σημερινά", "σημερινα"],
        &["Χθες", "χτες", "χθεσινά", "χθεσινα"],
        &[
            "Αυτή την εβδομάδα",
            "αυτήν την εβδομάδα",
            "αυτή τη βδομάδα",
            "αυτη την εβδομαδα",
        ],
        &[
            "Προηγούμενη εβδομάδα",
            "την προηγούμενη εβδομάδα",
            "περασμένη εβδομάδα",
            "την περασμένη εβδομάδα",
            "την περασμένη βδομάδα",
            "περασμενη εβδομαδα",
        ],
        &[
            "Αυτόν τον μήνα",
            "αυτό τον μήνα",
            "αυτόν το μήνα",
            "αυτο τον μηνα",
        ],
        &[
            "Προηγούμενος μήνας",
            "τον προηγούμενο μήνα",
            "προηγούμενο μήνα",
            "τον περασμένο μήνα",
            "περασμένο μήνα",
            "περασμενο μηνα",
        ],
        &["Φέτος", "φετος", "φετινά"],
        &[
            "Πέρσι",
            "πέρυσι",
            "περσι",
            "περσινά",
            "την προηγούμενη χρονιά",
        ],
    ],
    connectors: &["από", "απο", "της", "του"],
    markers: &["αρχείο", "αρχεία", "αρχεια", "τροποποιημένα", "αλλαγμένα"],
};

const EN: DateText = DateText {
    section: "Files by date",
    files: "Words for files",
    periods: [
        &["Today", "today's"],
        &["Yesterday", "yesterday's"],
        &["This week", "this week's"],
        &["Last week", "last week's", "previous week"],
        &["This month", "this month's"],
        &["Last month", "last month's", "previous month"],
        &["This year", "this year's"],
        &["Last year", "last year's", "previous year"],
    ],
    connectors: &["from", "of", "in"],
    markers: &["file", "files", "modified", "changed", "edited"],
};

const ES: DateText = DateText {
    section: "Archivos por fecha",
    files: "Palabras para archivos",
    periods: [
        &["Hoy"],
        &["Ayer"],
        &["Esta semana"],
        &["La semana pasada", "semana pasada"],
        &["Este mes"],
        &["El mes pasado", "mes pasado"],
        &["Este año"],
        &["El año pasado", "año pasado"],
    ],
    connectors: &["de", "del"],
    markers: &[
        "archivo",
        "archivos",
        "fichero",
        "ficheros",
        "modificado",
        "modificados",
        "modificadas",
    ],
};

const ET: DateText = DateText {
    section: "Failid kuupäeva järgi",
    files: "Sõnad failide kohta",
    periods: [
        &["Täna", "tänased", "tänane"],
        &["Eile", "eilsed", "eilne"],
        &["Sel nädalal", "see nädal", "selle nädala"],
        &[
            "Eelmisel nädalal",
            "eelmine nädal",
            "eelmise nädala",
            "möödunud nädalal",
        ],
        &["Sel kuul", "see kuu", "selle kuu"],
        &[
            "Eelmisel kuul",
            "eelmine kuu",
            "eelmise kuu",
            "möödunud kuul",
        ],
        &["Sel aastal", "see aasta", "selle aasta", "tänavu"],
        &[
            "Eelmisel aastal",
            "eelmine aasta",
            "eelmise aasta",
            "mullu",
            "möödunud aastal",
        ],
    ],
    connectors: &[],
    markers: &["fail", "failid", "faile", "muudetud"],
};

const FI: DateText = DateText {
    section: "Tiedostot päivämäärän mukaan",
    files: "Sanat tiedostoille",
    periods: [
        &["Tänään", "tämän päivän", "tämänpäiväiset"],
        &["Eilen", "eiliset", "eilisen", "eilisen päivän"],
        &["Tällä viikolla", "tämä viikko", "tämän viikon"],
        &[
            "Viime viikolla",
            "viime viikko",
            "viime viikon",
            "edellisellä viikolla",
        ],
        &["Tässä kuussa", "tämä kuu", "tämän kuun"],
        &[
            "Viime kuussa",
            "viime kuu",
            "viime kuun",
            "edellisessä kuussa",
        ],
        &["Tänä vuonna", "tämä vuosi", "tämän vuoden"],
        &[
            "Viime vuonna",
            "viime vuosi",
            "viime vuoden",
            "edellisenä vuonna",
        ],
    ],
    connectors: &[],
    markers: &[
        "tiedosto",
        "tiedostot",
        "tiedostoja",
        "muokatut",
        "muokattu",
        "muutetut",
    ],
};

const FR: DateText = DateText {
    section: "Fichiers par date",
    files: "Mots pour les fichiers",
    periods: [
        &["Aujourd'hui"],
        &["Hier"],
        &["Cette semaine"],
        &[
            "La semaine dernière",
            "semaine dernière",
            "la semaine passée",
            "semaine passée",
        ],
        &["Ce mois-ci", "ce mois"],
        &["Le mois dernier", "mois dernier", "le mois passé"],
        &["Cette année"],
        &[
            "L'année dernière",
            "année dernière",
            "l'an dernier",
            "an dernier",
            "l'année passée",
        ],
    ],
    connectors: &["de", "du", "d'"],
    markers: &[
        "fichier",
        "fichiers",
        "modifié",
        "modifiés",
        "modifiée",
        "modifiées",
    ],
};

const GA: DateText = DateText {
    section: "Comhaid de réir dáta",
    files: "Focail do chomhaid",
    periods: [
        &["Inniu"],
        &["Inné"],
        &["An tseachtain seo"],
        &[
            "An tseachtain seo caite",
            "an tseachtain seo chaite",
            "an tseachtain seo a chuaigh thart",
        ],
        &["An mhí seo"],
        &["An mhí seo caite", "an mhí seo chaite"],
        &["I mbliana", "an bhliain seo"],
        &["Anuraidh", "an bhliain seo caite"],
    ],
    connectors: &["ó"],
    markers: &["comhad", "comhaid", "athraithe"],
};

const HR: DateText = DateText {
    section: "Datoteke po datumu",
    files: "Riječi za datoteke",
    periods: [
        &["Danas", "današnje"],
        &["Jučer", "jučerašnje"],
        &["Ovaj tjedan", "ovog tjedna", "ovoga tjedna"],
        &["Prošli tjedan", "prošlog tjedna", "prošloga tjedna"],
        &["Ovaj mjesec", "ovog mjeseca", "ovoga mjeseca"],
        &["Prošli mjesec", "prošlog mjeseca", "prošloga mjeseca"],
        &["Ove godine", "ova godina", "ovogodišnje"],
        &["Prošle godine", "prošla godina", "lani", "prošlogodišnje"],
    ],
    connectors: &["od", "iz", "s", "sa"],
    markers: &[
        "datoteka",
        "datoteke",
        "datoteku",
        "izmijenjene",
        "promijenjene",
    ],
};

const HU: DateText = DateText {
    section: "Fájlok dátum szerint",
    files: "Fájlokat jelentő szavak",
    periods: [
        &["Ma", "mai"],
        &["Tegnap", "tegnapi"],
        &["Ezen a héten", "e héten", "a héten", "e heti", "ezheti"],
        &[
            "Múlt héten",
            "a múlt héten",
            "előző héten",
            "múlt heti",
            "múltheti",
        ],
        &["Ebben a hónapban", "e hónapban", "e havi"],
        &[
            "Múlt hónapban",
            "a múlt hónapban",
            "előző hónapban",
            "múlt havi",
        ],
        &["Idén", "ebben az évben", "idei"],
        &["Tavaly", "tavalyi", "múlt évben", "előző évben"],
    ],
    connectors: &[],
    markers: &[
        "fájl",
        "fájlok",
        "fájlokat",
        "fájlt",
        "módosított",
        "módosítva",
    ],
};

const IT: DateText = DateText {
    section: "File per data",
    files: "Parole per i file",
    periods: [
        &["Oggi", "odierni"],
        &["Ieri"],
        &["Questa settimana"],
        &[
            "Settimana scorsa",
            "la settimana scorsa",
            "scorsa settimana",
            "la scorsa settimana",
        ],
        &["Questo mese"],
        &[
            "Mese scorso",
            "il mese scorso",
            "scorso mese",
            "lo scorso mese",
        ],
        &["Quest'anno", "questo anno"],
        &[
            "Anno scorso",
            "l'anno scorso",
            "scorso anno",
            "lo scorso anno",
        ],
    ],
    connectors: &[
        "di", "del", "della", "dello", "dell'", "da", "dal", "dalla", "dall'", "nel", "nella", "in",
    ],
    markers: &[
        "file",
        "modificati",
        "modificato",
        "modificata",
        "modificate",
    ],
};

const LT: DateText = DateText {
    section: "Failai pagal datą",
    files: "Žodžiai failams",
    periods: [
        &["Šiandien", "šiandienos", "šiandieniniai"],
        &["Vakar", "vakarykščiai", "vakar dienos"],
        &["Šią savaitę", "šios savaitės"],
        &[
            "Praėjusią savaitę",
            "praėjusios savaitės",
            "pereitą savaitę",
        ],
        &["Šį mėnesį", "šio mėnesio"],
        &["Praėjusį mėnesį", "praėjusio mėnesio", "pereitą mėnesį"],
        &["Šiais metais", "šių metų", "šiemet"],
        &[
            "Praėjusiais metais",
            "praėjusių metų",
            "pernai",
            "pernykščiai",
        ],
    ],
    connectors: &["nuo", "iš"],
    markers: &["failas", "failai", "failų", "pakeisti", "redaguoti"],
};

const LV: DateText = DateText {
    section: "Faili pēc datuma",
    files: "Vārdi failiem",
    periods: [
        &["Šodien", "šodienas"],
        &["Vakar", "vakardienas", "vakarējie"],
        &["Šonedēļ", "šajā nedēļā", "šīs nedēļas"],
        &[
            "Pagājušajā nedēļā",
            "pagājušo nedēļu",
            "pagājušās nedēļas",
            "iepriekšējā nedēļā",
        ],
        &["Šomēnes", "šajā mēnesī", "šī mēneša"],
        &[
            "Pagājušajā mēnesī",
            "pagājušo mēnesi",
            "pagājušā mēneša",
            "iepriekšējā mēnesī",
        ],
        &["Šogad", "šajā gadā", "šī gada"],
        &["Pagājušajā gadā", "pērn", "pagājušā gada", "pagājušo gadu"],
    ],
    connectors: &["no"],
    markers: &[
        "fails",
        "faili",
        "failus",
        "failu",
        "mainītie",
        "mainīti",
        "rediģētie",
    ],
};

const MT: DateText = DateText {
    section: "Fajls skont id-data",
    files: "Kliem għall-fajls",
    periods: [
        &["Illum", "tal-lum"],
        &["Ilbieraħ", "tal-bieraħ"],
        &["Din il-ġimgħa"],
        &["Il-ġimgħa li għaddiet", "il-ġimgħa l-oħra"],
        &["Dan ix-xahar"],
        &["Ix-xahar li għadda", "ix-xahar l-ieħor"],
        &["Din is-sena", "dis-sena"],
        &["Is-sena li għaddiet", "is-sena l-oħra"],
    ],
    connectors: &["ta'", "minn"],
    markers: &["fajl", "fajls", "fajlijiet", "mibdula", "modifikati"],
};

const NL: DateText = DateText {
    section: "Bestanden op datum",
    files: "Woorden voor bestanden",
    periods: [
        &["Vandaag"],
        &["Gisteren"],
        &["Deze week"],
        &["Vorige week", "afgelopen week"],
        &["Deze maand"],
        &["Vorige maand", "afgelopen maand"],
        &["Dit jaar"],
        &["Vorig jaar", "vorige jaar", "afgelopen jaar"],
    ],
    connectors: &["van", "uit"],
    markers: &[
        "bestand",
        "bestanden",
        "gewijzigd",
        "gewijzigde",
        "bewerkt",
        "bewerkte",
    ],
};

const PL: DateText = DateText {
    section: "Pliki według daty",
    files: "Słowa oznaczające pliki",
    periods: [
        &["Dzisiaj", "dziś", "dzisiejsze"],
        &["Wczoraj", "wczorajsze"],
        &["W tym tygodniu", "ten tydzień", "tego tygodnia"],
        &[
            "W zeszłym tygodniu",
            "zeszły tydzień",
            "zeszłego tygodnia",
            "w ubiegłym tygodniu",
            "ubiegłego tygodnia",
            "w poprzednim tygodniu",
            "poprzedniego tygodnia",
        ],
        &["W tym miesiącu", "ten miesiąc", "tego miesiąca"],
        &[
            "W zeszłym miesiącu",
            "zeszły miesiąc",
            "zeszłego miesiąca",
            "w ubiegłym miesiącu",
            "ubiegłego miesiąca",
            "poprzedniego miesiąca",
        ],
        &["W tym roku", "ten rok", "tego roku", "tegoroczne"],
        &[
            "W zeszłym roku",
            "zeszły rok",
            "zeszłego roku",
            "w ubiegłym roku",
            "ubiegłego roku",
            "zeszłoroczne",
        ],
    ],
    connectors: &["z", "od"],
    markers: &[
        "plik",
        "pliki",
        "plików",
        "zmienione",
        "zmodyfikowane",
        "edytowane",
    ],
};

const PT: DateText = DateText {
    section: "Ficheiros por data",
    files: "Palavras para ficheiros",
    periods: [
        &["Hoje"],
        &["Ontem"],
        &["Esta semana"],
        &["Semana passada", "a semana passada"],
        &["Este mês"],
        &["Mês passado", "o mês passado"],
        &["Este ano"],
        &["Ano passado", "o ano passado"],
    ],
    connectors: &["de", "da", "do"],
    markers: &[
        "ficheiro",
        "ficheiros",
        "arquivo",
        "arquivos",
        "modificado",
        "modificados",
        "modificadas",
        "alterados",
    ],
};

const RO: DateText = DateText {
    section: "Fișiere după dată",
    files: "Cuvinte pentru fișiere",
    periods: [
        &["Azi", "astăzi"],
        &["Ieri"],
        &["Săptămâna aceasta", "săptămâna asta", "această săptămână"],
        &["Săptămâna trecută"],
        &["Luna aceasta", "luna asta", "această lună"],
        &["Luna trecută"],
        &["Anul acesta", "anul ăsta", "acest an"],
        &["Anul trecut"],
    ],
    connectors: &["de", "din"],
    markers: &[
        "fișier",
        "fișiere",
        "fişier",
        "fişiere",
        "modificate",
        "modificat",
    ],
};

const SK: DateText = DateText {
    section: "Súbory podľa dátumu",
    files: "Slová pre súbory",
    periods: [
        &["Dnes", "dnešné"],
        &["Včera", "včerajšie"],
        &["Tento týždeň", "tohto týždňa"],
        &["Minulý týždeň", "minulého týždňa", "minulom týždni"],
        &["Tento mesiac", "tohto mesiaca"],
        &["Minulý mesiac", "minulého mesiaca", "minulom mesiaci"],
        &["Tento rok", "tohto roku", "tohto roka", "tohtoročné"],
        &[
            "Minulý rok",
            "minulého roku",
            "minulého roka",
            "vlani",
            "vlaňajšie",
        ],
    ],
    connectors: &["z", "zo", "od"],
    markers: &["súbor", "súbory", "súborov", "zmenené", "upravené"],
};

const SL: DateText = DateText {
    section: "Datoteke po datumu",
    files: "Besede za datoteke",
    periods: [
        &["Danes", "današnje"],
        &["Včeraj", "včerajšnje"],
        &["Ta teden", "tega tedna"],
        &[
            "Prejšnji teden",
            "prejšnjega tedna",
            "pretekli teden",
            "preteklega tedna",
        ],
        &["Ta mesec", "tega meseca"],
        &["Prejšnji mesec", "prejšnjega meseca", "pretekli mesec"],
        &["Letos", "to leto", "tega leta", "letošnje"],
        &[
            "Lani",
            "lansko leto",
            "prejšnje leto",
            "prejšnjega leta",
            "lanske",
        ],
    ],
    connectors: &["od", "iz", "s"],
    markers: &["datoteka", "datoteke", "datotek", "spremenjene", "urejene"],
};

const SV: DateText = DateText {
    section: "Filer efter datum",
    files: "Ord för filer",
    periods: [
        &["I dag", "idag", "dagens"],
        &["I går", "igår", "gårdagens"],
        &["Denna vecka", "den här veckan", "i veckan", "veckans"],
        &["Förra veckan", "förra veckans"],
        &["Denna månad", "den här månaden", "i månaden", "månadens"],
        &["Förra månaden", "förra månadens"],
        &["I år", "detta år", "det här året", "årets"],
        &["Förra året", "i fjol", "förra årets"],
    ],
    connectors: &["från"],
    markers: &["fil", "filer", "filerna", "ändrade", "ändrad", "redigerade"],
};
