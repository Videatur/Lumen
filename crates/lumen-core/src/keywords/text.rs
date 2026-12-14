//! Text of the keyword reference, in every language.
//!
//! Kept next to the feature (like the notes) so that a missing language is
//! a compile error in one place.

use crate::i18n::{self, Lang};

/// The keyword reference's text in one language.
#[derive(Debug)]
pub struct KeywordsText {
    /// Heading of the settings category ("Parole chiave").
    pub section: &'static str,
    /// Label of the choice of the language shown.
    pub language: &'static str,
    /// Which languages are understood: the interface one and English.
    pub note: &'static str,
    /// Words before the user's text ("meteo …").
    pub before: &'static str,
    /// Words after the user's text ("… meteo").
    pub after: &'static str,
    /// Words between the keyword and the place ("meteo a Roma").
    pub linking: &'static str,
    /// Words between an amount and its unit ("10 km in mi").
    pub between: &'static str,
    /// Words before the time of an alarm ("sveglia alle 7:30").
    pub time: &'static str,
    /// "20% di 80".
    pub percent: &'static str,
    /// A file extension typed as a tag.
    pub extension: &'static str,
    /// A search of folders by name (`/documenti`).
    pub folders: &'static str,
    /// Heading of the file-type tags; says that Tab sets them.
    pub file_types: &'static str,
}

/// The text of the active language.
pub fn text() -> &'static KeywordsText {
    of(i18n::lang())
}

/// The keyword reference's text in `lang`.
pub fn of(lang: Lang) -> &'static KeywordsText {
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

const BG: KeywordsText = KeywordsText {
    section: "Ключови думи",
    language: "Език на ключовите думи",
    note: "Lumen разбира думите на езика на интерфейса и винаги тези на английски",
    before: "Преди текста",
    after: "След текста",
    linking: "Свързваща дума",
    between: "Между количество и мерна единица",
    time: "Преди часа",
    percent: "Процент",
    extension: "Разширение",
    folders: "Търси папка",
    file_types: "Типове файлове (натисни Tab)",
};

const CS: KeywordsText = KeywordsText {
    section: "Klíčová slova",
    language: "Jazyk klíčových slov",
    note: "Lumen rozumí slovům v jazyce rozhraní a vždy i anglickým",
    before: "Před textem",
    after: "Za textem",
    linking: "Spojovací slovo",
    between: "Mezi množstvím a jednotkou",
    time: "Před časem",
    percent: "Procento",
    extension: "Přípona",
    folders: "Hledat složku",
    file_types: "Typy souborů (stiskni Tab)",
};

const DA: KeywordsText = KeywordsText {
    section: "Nøgleord",
    language: "Nøgleordenes sprog",
    note: "Lumen forstår ord på grænsefladens sprog og altid på engelsk",
    before: "Før teksten",
    after: "Efter teksten",
    linking: "Forbindelsesord",
    between: "Mellem mængde og enhed",
    time: "Før klokkeslættet",
    percent: "Procent",
    extension: "Filtypeendelse",
    folders: "Søg efter en mappe",
    file_types: "Filtyper (tryk Tab)",
};

const DE: KeywordsText = KeywordsText {
    section: "Schlüsselwörter",
    language: "Sprache der Schlüsselwörter",
    note: "Lumen versteht die Wörter der Oberflächensprache und immer die englischen",
    before: "Vor dem Text",
    after: "Nach dem Text",
    linking: "Verbindungswort",
    between: "Zwischen Menge und Einheit",
    time: "Vor der Uhrzeit",
    percent: "Prozent",
    extension: "Dateiendung",
    folders: "Ordner suchen",
    file_types: "Dateitypen (Tab drücken)",
};

const EL: KeywordsText = KeywordsText {
    section: "Λέξεις-κλειδιά",
    language: "Γλώσσα λέξεων-κλειδιών",
    note: "Το Lumen καταλαβαίνει τις λέξεις της γλώσσας της διεπαφής και πάντα τις αγγλικές",
    before: "Πριν από το κείμενο",
    after: "Μετά το κείμενο",
    linking: "Συνδετική λέξη",
    between: "Ανάμεσα σε ποσότητα και μονάδα",
    time: "Πριν από την ώρα",
    percent: "Ποσοστό",
    extension: "Επέκταση",
    folders: "Αναζήτηση φακέλου",
    file_types: "Τύποι αρχείων (πάτησε Tab)",
};

const EN: KeywordsText = KeywordsText {
    section: "Keywords",
    language: "Keyword language",
    note: "Lumen understands the words of the interface language and always the English ones",
    before: "Before the text",
    after: "After the text",
    linking: "Linking word",
    between: "Between amount and unit",
    time: "Before the time",
    percent: "Percentage",
    extension: "Extension",
    folders: "Find a folder",
    file_types: "File types (press Tab)",
};

const ES: KeywordsText = KeywordsText {
    section: "Palabras clave",
    language: "Idioma de las palabras clave",
    note: "Lumen entiende las palabras del idioma de la interfaz y siempre las inglesas",
    before: "Antes del texto",
    after: "Después del texto",
    linking: "Palabra de enlace",
    between: "Entre cantidad y unidad",
    time: "Antes de la hora",
    percent: "Porcentaje",
    extension: "Extensión",
    folders: "Buscar una carpeta",
    file_types: "Tipos de archivo (pulsa Tab)",
};

const ET: KeywordsText = KeywordsText {
    section: "Märksõnad",
    language: "Märksõnade keel",
    note: "Lumen mõistab liidese keele sõnu ja alati ka ingliskeelseid",
    before: "Enne teksti",
    after: "Pärast teksti",
    linking: "Sidesõna",
    between: "Koguse ja ühiku vahel",
    time: "Enne kellaaega",
    percent: "Protsent",
    extension: "Laiend",
    folders: "Otsi kausta",
    file_types: "Failitüübid (vajuta Tab)",
};

const FI: KeywordsText = KeywordsText {
    section: "Avainsanat",
    language: "Avainsanojen kieli",
    note: "Lumen ymmärtää käyttöliittymän kielen sanat ja aina myös englanninkieliset",
    before: "Ennen tekstiä",
    after: "Tekstin jälkeen",
    linking: "Sidesana",
    between: "Määrän ja yksikön välissä",
    time: "Ennen kellonaikaa",
    percent: "Prosentti",
    extension: "Tiedostopääte",
    folders: "Etsi kansio",
    file_types: "Tiedostotyypit (paina Tab)",
};

const FR: KeywordsText = KeywordsText {
    section: "Mots-clés",
    language: "Langue des mots-clés",
    note: "Lumen comprend les mots de la langue de l’interface et toujours ceux en anglais",
    before: "Avant le texte",
    after: "Après le texte",
    linking: "Mot de liaison",
    between: "Entre quantité et unité",
    time: "Avant l’heure",
    percent: "Pourcentage",
    extension: "Extension",
    folders: "Chercher un dossier",
    file_types: "Types de fichiers (appuyez sur Tab)",
};

const GA: KeywordsText = KeywordsText {
    section: "Eochairfhocail",
    language: "Teanga na n-eochairfhocal",
    note: "Tuigeann Lumen focail theanga na comhéadan agus focail Bhéarla i gcónaí",
    before: "Roimh an téacs",
    after: "I ndiaidh an téacs",
    linking: "Focal nasctha",
    between: "Idir méid agus aonad",
    time: "Roimh an am",
    percent: "Céatadán",
    extension: "Iarmhír",
    folders: "Aimsigh fillteán",
    file_types: "Cineálacha comhaid (brúigh Tab)",
};

const HR: KeywordsText = KeywordsText {
    section: "Ključne riječi",
    language: "Jezik ključnih riječi",
    note: "Lumen razumije riječi jezika sučelja i uvijek one na engleskom",
    before: "Prije teksta",
    after: "Nakon teksta",
    linking: "Vezna riječ",
    between: "Između količine i jedinice",
    time: "Prije vremena",
    percent: "Postotak",
    extension: "Nastavak",
    folders: "Pronađi mapu",
    file_types: "Vrste datoteka (pritisni Tab)",
};

const HU: KeywordsText = KeywordsText {
    section: "Kulcsszavak",
    language: "A kulcsszavak nyelve",
    note: "A Lumen érti a felület nyelvének szavait és mindig az angolokat is",
    before: "A szöveg előtt",
    after: "A szöveg után",
    linking: "Kötőszó",
    between: "A mennyiség és a mértékegység között",
    time: "Az időpont előtt",
    percent: "Százalék",
    extension: "Kiterjesztés",
    folders: "Mappa keresése",
    file_types: "Fájltípusok (nyomd meg a Tabot)",
};

const IT: KeywordsText = KeywordsText {
    section: "Parole chiave",
    language: "Lingua delle parole chiave",
    note: "Lumen capisce le parole della lingua dell’interfaccia e sempre quelle inglesi",
    before: "Prima del testo",
    after: "Dopo il testo",
    linking: "Parola di collegamento",
    between: "Tra quantità e unità",
    time: "Prima dell’ora",
    percent: "Percentuale",
    extension: "Estensione",
    folders: "Cerca una cartella",
    file_types: "Tipi di file (premi Tab)",
};

const LT: KeywordsText = KeywordsText {
    section: "Raktažodžiai",
    language: "Raktažodžių kalba",
    note: "Lumen supranta sąsajos kalbos žodžius ir visada angliškus",
    before: "Prieš tekstą",
    after: "Po teksto",
    linking: "Jungiamasis žodis",
    between: "Tarp kiekio ir vieneto",
    time: "Prieš laiką",
    percent: "Procentas",
    extension: "Plėtinys",
    folders: "Rasti aplanką",
    file_types: "Failų tipai (paspausk Tab)",
};

const LV: KeywordsText = KeywordsText {
    section: "Atslēgvārdi",
    language: "Atslēgvārdu valoda",
    note: "Lumen saprot saskarnes valodas vārdus un vienmēr arī angļu vārdus",
    before: "Pirms teksta",
    after: "Pēc teksta",
    linking: "Saistītājvārds",
    between: "Starp daudzumu un mērvienību",
    time: "Pirms laika",
    percent: "Procenti",
    extension: "Paplašinājums",
    folders: "Meklēt mapi",
    file_types: "Failu tipi (nospied Tab)",
};

const MT: KeywordsText = KeywordsText {
    section: "Kliem ewlenin",
    language: "Lingwa tal-kliem ewlenin",
    note: "Lumen jifhem il-kliem tal-lingwa tal-interfaċċja u dejjem dak bl-Ingliż",
    before: "Qabel it-test",
    after: "Wara t-test",
    linking: "Kelma ta’ konnessjoni",
    between: "Bejn ammont u unità",
    time: "Qabel il-ħin",
    percent: "Perċentwal",
    extension: "Estensjoni",
    folders: "Fittex folder",
    file_types: "Tipi ta’ fajls (agħfas Tab)",
};

const NL: KeywordsText = KeywordsText {
    section: "Trefwoorden",
    language: "Taal van de trefwoorden",
    note: "Lumen begrijpt de woorden van de interfacetaal en altijd de Engelse",
    before: "Voor de tekst",
    after: "Na de tekst",
    linking: "Verbindingswoord",
    between: "Tussen hoeveelheid en eenheid",
    time: "Voor de tijd",
    percent: "Percentage",
    extension: "Extensie",
    folders: "Map zoeken",
    file_types: "Bestandstypen (druk op Tab)",
};

const PL: KeywordsText = KeywordsText {
    section: "Słowa kluczowe",
    language: "Język słów kluczowych",
    note: "Lumen rozumie słowa w języku interfejsu i zawsze angielskie",
    before: "Przed tekstem",
    after: "Po tekście",
    linking: "Słowo łączące",
    between: "Między ilością a jednostką",
    time: "Przed godziną",
    percent: "Procent",
    extension: "Rozszerzenie",
    folders: "Znajdź folder",
    file_types: "Typy plików (naciśnij Tab)",
};

const PT: KeywordsText = KeywordsText {
    section: "Palavras-chave",
    language: "Idioma das palavras-chave",
    note: "O Lumen entende as palavras do idioma da interface e sempre as inglesas",
    before: "Antes do texto",
    after: "Depois do texto",
    linking: "Palavra de ligação",
    between: "Entre quantidade e unidade",
    time: "Antes da hora",
    percent: "Percentagem",
    extension: "Extensão",
    folders: "Procurar uma pasta",
    file_types: "Tipos de ficheiro (prima Tab)",
};

const RO: KeywordsText = KeywordsText {
    section: "Cuvinte cheie",
    language: "Limba cuvintelor cheie",
    note: "Lumen înțelege cuvintele din limba interfeței și mereu pe cele în engleză",
    before: "Înainte de text",
    after: "După text",
    linking: "Cuvânt de legătură",
    between: "Între cantitate și unitate",
    time: "Înainte de oră",
    percent: "Procent",
    extension: "Extensie",
    folders: "Caută un dosar",
    file_types: "Tipuri de fișiere (apasă Tab)",
};

const SK: KeywordsText = KeywordsText {
    section: "Kľúčové slová",
    language: "Jazyk kľúčových slov",
    note: "Lumen rozumie slovám v jazyku rozhrania a vždy aj anglickým",
    before: "Pred textom",
    after: "Za textom",
    linking: "Spojovacie slovo",
    between: "Medzi množstvom a jednotkou",
    time: "Pred časom",
    percent: "Percento",
    extension: "Prípona",
    folders: "Hľadať priečinok",
    file_types: "Typy súborov (stlač Tab)",
};

const SL: KeywordsText = KeywordsText {
    section: "Ključne besede",
    language: "Jezik ključnih besed",
    note: "Lumen razume besede jezika vmesnika in vedno tudi angleške",
    before: "Pred besedilom",
    after: "Za besedilom",
    linking: "Vezna beseda",
    between: "Med količino in enoto",
    time: "Pred uro",
    percent: "Odstotek",
    extension: "Končnica",
    folders: "Poišči mapo",
    file_types: "Vrste datotek (pritisni Tab)",
};

const SV: KeywordsText = KeywordsText {
    section: "Nyckelord",
    language: "Nyckelordens språk",
    note: "Lumen förstår orden på gränssnittets språk och alltid de engelska",
    before: "Före texten",
    after: "Efter texten",
    linking: "Bindeord",
    between: "Mellan mängd och enhet",
    time: "Före klockslaget",
    percent: "Procent",
    extension: "Filändelse",
    folders: "Sök en mapp",
    file_types: "Filtyper (tryck Tab)",
};
