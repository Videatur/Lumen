//! Text and trigger keywords of the dictionary, in every language.
//!
//! Kept next to the feature (like the Wikipedia panel) so that a missing
//! language is a compile error in one place. Keywords are lower case; the
//! longest matching one wins, so `definizione di` is tried before
//! `definizione`. A prefix that ends with an apostrophe is elided onto the
//! word (`définition d'amour`). Suffixes follow the word (`casa
//! significato`, `house meaning`).

use crate::i18n::{self, Lang};

/// The dictionary's text in one language.
#[derive(Debug)]
pub struct DictionaryText {
    /// Name of the result category in the settings ("Dizionario").
    pub section: &'static str,
    /// Heading of the row in the results ("Definizione"), like Spotlight.
    pub heading: &'static str,
    /// Heading of the etymology in the panel ("Origine").
    pub origin: &'static str,
    /// The local name of Wiktionary ("Wikizionario").
    pub source: &'static str,
    /// Subtitle while the definition is being downloaded.
    pub loading: &'static str,
    pub not_found: &'static str,
    /// "No definition for “{}”".
    pub no_definition: &'static str,
    pub unavailable: &'static str,
    /// Shown when only the English Wiktionary had the word.
    pub in_english: &'static str,
    /// "Open in {}", with the name of the Wiktionary.
    pub open: &'static str,
    pub copy: &'static str,
    /// Words that come before the word to define.
    pub prefixes: &'static [&'static str],
    /// Words that come after it.
    pub suffixes: &'static [&'static str],
}

impl DictionaryText {
    /// Credit required by the CC BY-SA licence of the definitions.
    pub fn attribution(&self, source: &str) -> String {
        format!("{source} · CC BY-SA 4.0")
    }
}

/// The text of the active language.
pub fn text() -> &'static DictionaryText {
    of(i18n::lang())
}

/// The keywords to try: the active language, then English.
pub(super) fn keyword_texts() -> impl Iterator<Item = &'static DictionaryText> {
    let active = i18n::lang();
    std::iter::once(of(active)).chain((active != Lang::En).then(|| of(Lang::En)))
}

pub fn of(lang: Lang) -> &'static DictionaryText {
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

const BG: DictionaryText = DictionaryText {
    section: "Речник",
    heading: "Определение",
    origin: "Произход",
    source: "Уикиречник",
    loading: "Търсене в Уикиречник…",
    not_found: "Няма намерено определение",
    no_definition: "Няма определение за „{}“",
    unavailable: "Уикиречник е недостъпен",
    in_english: "Определения на английски",
    open: "Отвори в {}",
    copy: "Копирай определението",
    prefixes: &[
        "дефиниция на",
        "дефиниция",
        "значение на",
        "какво означава",
        "определи",
    ],
    suffixes: &["значение"],
};

const CS: DictionaryText = DictionaryText {
    section: "Slovník",
    heading: "Definice",
    origin: "Původ",
    source: "Wikislovník",
    loading: "Hledání ve Wikislovníku…",
    not_found: "Definice nenalezena",
    no_definition: "Pro „{}“ není definice",
    unavailable: "Wikislovník není dostupný",
    in_english: "Definice v angličtině",
    open: "Otevřít: {}",
    copy: "Kopírovat definici",
    prefixes: &[
        "definuj",
        "definice slova",
        "definice",
        "význam slova",
        "co znamená",
    ],
    suffixes: &["význam"],
};

const DA: DictionaryText = DictionaryText {
    section: "Ordbog",
    heading: "Definition",
    origin: "Oprindelse",
    source: "Wiktionary",
    loading: "Søger i Wiktionary…",
    not_found: "Ingen definition fundet",
    no_definition: "Ingen definition af “{}”",
    unavailable: "Wiktionary er ikke tilgængelig",
    in_english: "Definitioner på engelsk",
    open: "Åbn i {}",
    copy: "Kopiér definitionen",
    prefixes: &["definer", "definition af", "betydning af", "hvad betyder"],
    suffixes: &["betydning"],
};

const DE: DictionaryText = DictionaryText {
    section: "Wörterbuch",
    heading: "Definition",
    origin: "Herkunft",
    source: "Wiktionary",
    loading: "Suche im Wiktionary…",
    not_found: "Keine Definition gefunden",
    no_definition: "Keine Definition für „{}“",
    unavailable: "Wiktionary nicht erreichbar",
    in_english: "Definitionen auf Englisch",
    open: "Im {} öffnen",
    copy: "Definition kopieren",
    prefixes: &[
        "definiere",
        "definition von",
        "bedeutung von",
        "was bedeutet",
        "was heißt",
    ],
    suffixes: &["bedeutung"],
};

const EL: DictionaryText = DictionaryText {
    section: "Λεξικό",
    heading: "Ορισμός",
    origin: "Προέλευση",
    source: "Βικιλεξικό",
    loading: "Αναζήτηση στο Βικιλεξικό…",
    not_found: "Δεν βρέθηκε ορισμός",
    no_definition: "Δεν υπάρχει ορισμός για «{}»",
    unavailable: "Το Βικιλεξικό δεν είναι διαθέσιμο",
    in_english: "Ορισμοί στα αγγλικά",
    open: "Άνοιγμα στο {}",
    copy: "Αντιγραφή ορισμού",
    prefixes: &[
        "όρισε",
        "ορισμός του",
        "ορισμός",
        "σημασία του",
        "τι σημαίνει",
    ],
    suffixes: &["σημασία"],
};

const EN: DictionaryText = DictionaryText {
    section: "Dictionary",
    heading: "Definition",
    origin: "Origin",
    source: "Wiktionary",
    loading: "Searching Wiktionary…",
    not_found: "No definition found",
    no_definition: "No definition for “{}”",
    unavailable: "Wiktionary is unavailable",
    in_english: "Definitions in English",
    open: "Open in {}",
    copy: "Copy definition",
    prefixes: &["define", "definition of", "meaning of"],
    suffixes: &["meaning", "definition"],
};

const ES: DictionaryText = DictionaryText {
    section: "Diccionario",
    heading: "Definición",
    origin: "Origen",
    source: "Wikcionario",
    loading: "Buscando en Wikcionario…",
    not_found: "No se encontró ninguna definición",
    no_definition: "No hay definición de «{}»",
    unavailable: "Wikcionario no está disponible",
    in_english: "Definiciones en inglés",
    open: "Abrir en {}",
    copy: "Copiar la definición",
    prefixes: &[
        "definir",
        "define",
        "definición de",
        "significado de",
        "qué significa",
        "que significa",
    ],
    suffixes: &["significado"],
};

const ET: DictionaryText = DictionaryText {
    section: "Sõnaraamat",
    heading: "Definitsioon",
    origin: "Päritolu",
    source: "Vikisõnastik",
    loading: "Otsin Vikisõnastikust…",
    not_found: "Definitsiooni ei leitud",
    no_definition: "Sõnale „{}“ pole definitsiooni",
    unavailable: "Vikisõnastik pole saadaval",
    in_english: "Definitsioonid inglise keeles",
    open: "Ava: {}",
    copy: "Kopeeri definitsioon",
    prefixes: &["defineeri", "definitsioon", "mida tähendab"],
    suffixes: &["tähendus"],
};

const FI: DictionaryText = DictionaryText {
    section: "Sanakirja",
    heading: "Määritelmä",
    origin: "Alkuperä",
    source: "Wikisanakirja",
    loading: "Haetaan Wikisanakirjasta…",
    not_found: "Määritelmää ei löytynyt",
    no_definition: "Ei määritelmää sanalle ”{}”",
    unavailable: "Wikisanakirja ei ole käytettävissä",
    in_english: "Määritelmät englanniksi",
    open: "Avaa: {}",
    copy: "Kopioi määritelmä",
    prefixes: &["määrittele", "määritelmä", "mitä tarkoittaa"],
    suffixes: &["merkitys"],
};

const FR: DictionaryText = DictionaryText {
    section: "Dictionnaire",
    heading: "Définition",
    origin: "Origine",
    source: "Wiktionnaire",
    loading: "Recherche dans le Wiktionnaire…",
    not_found: "Aucune définition trouvée",
    no_definition: "Aucune définition pour « {} »",
    unavailable: "Wiktionnaire indisponible",
    in_english: "Définitions en anglais",
    open: "Ouvrir dans : {}",
    copy: "Copier la définition",
    prefixes: &[
        "définir",
        "définis",
        "définition de",
        "définition d'",
        "définition du",
        "signification de",
        "signification d'",
        "que veut dire",
        "que signifie",
    ],
    suffixes: &["définition"],
};

const GA: DictionaryText = DictionaryText {
    section: "Foclóir",
    heading: "Sainmhíniú",
    origin: "Bunús",
    source: "Vicífhoclóir",
    loading: "Ag cuardach i Vicífhoclóir…",
    not_found: "Níor aimsíodh sainmhíniú",
    no_definition: "Níl sainmhíniú ar “{}”",
    unavailable: "Níl Vicífhoclóir ar fáil",
    in_english: "Sainmhínithe i mBéarla",
    open: "Oscail: {}",
    copy: "Cóipeáil an sainmhíniú",
    prefixes: &["sainmhínigh", "sainmhíniú ar", "sainmhíniú", "brí"],
    suffixes: &[],
};

const HR: DictionaryText = DictionaryText {
    section: "Rječnik",
    heading: "Definicija",
    origin: "Podrijetlo",
    source: "Wječnik",
    loading: "Pretraživanje Wječnika…",
    not_found: "Definicija nije pronađena",
    no_definition: "Nema definicije za „{}”",
    unavailable: "Wječnik nije dostupan",
    in_english: "Definicije na engleskom",
    open: "Otvori: {}",
    copy: "Kopiraj definiciju",
    prefixes: &["definiraj", "definicija", "značenje riječi", "što znači"],
    suffixes: &["značenje"],
};

const HU: DictionaryText = DictionaryText {
    section: "Szótár",
    heading: "Meghatározás",
    origin: "Eredet",
    source: "Wikiszótár",
    loading: "Keresés a Wikiszótárban…",
    not_found: "Nem található meghatározás",
    no_definition: "Nincs meghatározás erre: „{}”",
    unavailable: "A Wikiszótár nem érhető el",
    in_english: "Angol nyelvű meghatározások",
    open: "Megnyitás: {}",
    copy: "Meghatározás másolása",
    prefixes: &["definiáld", "definíció", "mit jelent"],
    suffixes: &["jelentése", "jelentés", "definíció"],
};

const IT: DictionaryText = DictionaryText {
    section: "Dizionario",
    heading: "Definizione",
    origin: "Origine",
    source: "Wikizionario",
    loading: "Ricerca su Wikizionario…",
    not_found: "Nessuna definizione trovata",
    no_definition: "Nessuna definizione per «{}»",
    unavailable: "Wikizionario non raggiungibile",
    in_english: "Definizioni in inglese",
    open: "Apri su {}",
    copy: "Copia la definizione",
    prefixes: &[
        "definisci",
        "definizione di",
        "definizione",
        "significato di",
        "cosa significa",
        "che significa",
        "che cosa significa",
        "cosa vuol dire",
        "che vuol dire",
    ],
    suffixes: &["significato", "definizione"],
};

const LT: DictionaryText = DictionaryText {
    section: "Žodynas",
    heading: "Apibrėžimas",
    origin: "Kilmė",
    source: "Vikižodynas",
    loading: "Ieškoma Vikižodyne…",
    not_found: "Apibrėžimas nerastas",
    no_definition: "Nėra „{}“ apibrėžimo",
    unavailable: "Vikižodynas nepasiekiamas",
    in_english: "Apibrėžimai anglų kalba",
    open: "Atverti: {}",
    copy: "Kopijuoti apibrėžimą",
    prefixes: &["apibrėžk", "apibrėžimas", "ką reiškia"],
    suffixes: &["reikšmė"],
};

const LV: DictionaryText = DictionaryText {
    section: "Vārdnīca",
    heading: "Definīcija",
    origin: "Izcelsme",
    source: "Vikivārdnīca",
    loading: "Meklē Vikivārdnīcā…",
    not_found: "Definīcija nav atrasta",
    no_definition: "Nav definīcijas vārdam “{}”",
    unavailable: "Vikivārdnīca nav pieejama",
    in_english: "Definīcijas angļu valodā",
    open: "Atvērt: {}",
    copy: "Kopēt definīciju",
    prefixes: &["definē", "definīcija", "ko nozīmē"],
    suffixes: &["nozīme"],
};

const MT: DictionaryText = DictionaryText {
    section: "Dizzjunarju",
    heading: "Definizzjoni",
    origin: "Oriġini",
    source: "Wikizzjunarju",
    loading: "Qed infittex fil-Wikizzjunarju…",
    not_found: "Ma nstabet l-ebda definizzjoni",
    no_definition: "L-ebda definizzjoni għal “{}”",
    unavailable: "Il-Wikizzjunarju mhux disponibbli",
    in_english: "Definizzjonijiet bl-Ingliż",
    open: "Iftaħ: {}",
    copy: "Ikkopja d-definizzjoni",
    prefixes: &[
        "iddefinixxi",
        "definizzjoni ta'",
        "tifsira ta'",
        "x'tfisser",
    ],
    suffixes: &[],
};

const NL: DictionaryText = DictionaryText {
    section: "Woordenboek",
    heading: "Definitie",
    origin: "Herkomst",
    source: "WikiWoordenboek",
    loading: "Zoeken in WikiWoordenboek…",
    not_found: "Geen definitie gevonden",
    no_definition: "Geen definitie voor ‘{}’",
    unavailable: "WikiWoordenboek is niet bereikbaar",
    in_english: "Definities in het Engels",
    open: "Openen in {}",
    copy: "Definitie kopiëren",
    prefixes: &[
        "definieer",
        "definitie van",
        "betekenis van",
        "wat betekent",
        "wat is de betekenis van",
    ],
    suffixes: &["betekenis"],
};

const PL: DictionaryText = DictionaryText {
    section: "Słownik",
    heading: "Definicja",
    origin: "Pochodzenie",
    source: "Wikisłownik",
    loading: "Wyszukiwanie w Wikisłowniku…",
    not_found: "Nie znaleziono definicji",
    no_definition: "Brak definicji „{}”",
    unavailable: "Wikisłownik jest niedostępny",
    in_english: "Definicje po angielsku",
    open: "Otwórz: {}",
    copy: "Kopiuj definicję",
    prefixes: &[
        "zdefiniuj",
        "definicja słowa",
        "definicja",
        "znaczenie słowa",
        "znaczenie",
        "co znaczy",
        "co oznacza",
    ],
    suffixes: &[],
};

const PT: DictionaryText = DictionaryText {
    section: "Dicionário",
    heading: "Definição",
    origin: "Origem",
    source: "Wikcionário",
    loading: "Pesquisando no Wikcionário…",
    not_found: "Nenhuma definição encontrada",
    no_definition: "Nenhuma definição para “{}”",
    unavailable: "Wikcionário indisponível",
    in_english: "Definições em inglês",
    open: "Abrir no {}",
    copy: "Copiar a definição",
    prefixes: &[
        "definir",
        "defina",
        "definição de",
        "significado de",
        "o que significa",
        "que significa",
    ],
    suffixes: &["significado"],
};

const RO: DictionaryText = DictionaryText {
    section: "Dicționar",
    heading: "Definiție",
    origin: "Origine",
    source: "Wikționar",
    loading: "Se caută în Wikționar…",
    not_found: "Nicio definiție găsită",
    no_definition: "Nicio definiție pentru „{}”",
    unavailable: "Wikționarul nu este disponibil",
    in_english: "Definiții în engleză",
    open: "Deschide: {}",
    copy: "Copiază definiția",
    prefixes: &[
        "definește",
        "definiția",
        "definitia",
        "sensul",
        "ce înseamnă",
        "ce inseamna",
    ],
    suffixes: &[],
};

const SK: DictionaryText = DictionaryText {
    section: "Slovník",
    heading: "Definícia",
    origin: "Pôvod",
    source: "Wikislovník",
    loading: "Hľadá sa vo Wikislovníku…",
    not_found: "Definícia sa nenašla",
    no_definition: "Pre „{}“ nie je definícia",
    unavailable: "Wikislovník nie je dostupný",
    in_english: "Definície v angličtine",
    open: "Otvoriť: {}",
    copy: "Kopírovať definíciu",
    prefixes: &["definuj", "definícia", "význam slova", "čo znamená"],
    suffixes: &["význam"],
};

const SL: DictionaryText = DictionaryText {
    section: "Slovar",
    heading: "Definicija",
    origin: "Izvor",
    source: "Wikislovar",
    loading: "Iskanje po Wikislovarju…",
    not_found: "Definicije ni bilo mogoče najti",
    no_definition: "Ni definicije za »{}«",
    unavailable: "Wikislovar ni dosegljiv",
    in_english: "Definicije v angleščini",
    open: "Odpri: {}",
    copy: "Kopiraj definicijo",
    prefixes: &["definiraj", "definicija", "pomen besede", "kaj pomeni"],
    suffixes: &["pomen"],
};

const SV: DictionaryText = DictionaryText {
    section: "Ordbok",
    heading: "Definition",
    origin: "Ursprung",
    source: "Wiktionary",
    loading: "Söker i Wiktionary…",
    not_found: "Ingen definition hittades",
    no_definition: "Ingen definition av ”{}”",
    unavailable: "Wiktionary är inte tillgängligt",
    in_english: "Definitioner på engelska",
    open: "Öppna i {}",
    copy: "Kopiera definitionen",
    prefixes: &[
        "definiera",
        "definition av",
        "betydelse av",
        "betydelsen av",
        "vad betyder",
    ],
    suffixes: &["betydelse"],
};
