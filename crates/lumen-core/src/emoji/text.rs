//! Text of the emoji search, in every language.
//!
//! Kept next to the feature (like the GIFs) so that a missing language is
//! a compile error in one place. The names and keywords of the emoji come
//! from CLDR (see [`super::Catalog`]); the keywords that open the grid
//! (`emoji`, `emojis`) are the same in every language.

use crate::i18n::{self, Lang};

/// Section of the rows, the tag and the settings, the same in every
/// language.
pub const SECTION: &str = "Emoji";

/// The emoji search's text in one language.
#[derive(Debug)]
pub struct EmojiText {
    /// The search bar while the emoji tag is set.
    pub placeholder: &'static str,
    /// After a keyword: "Tab: cerca emoji".
    pub tab_hint: &'static str,
    /// Subtitle of the row of `emoji cuore`: Enter opens the grid.
    pub search: &'static str,
    /// Heading of the most used emoji, while nothing is typed.
    pub frequent: &'static str,
    pub not_found: &'static str,
    /// The option of the skin tone, in the settings.
    pub skin_tone: &'static str,
    /// The skin tone of the emoji as they come (yellow).
    pub tone_default: &'static str,
    /// Headings of the emoji's groups, in Unicode's order.
    pub groups: [&'static str; 8],
}

/// The text of the active language.
pub fn text() -> &'static EmojiText {
    of(i18n::lang())
}

pub fn of(lang: Lang) -> &'static EmojiText {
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

const BG: EmojiText = EmojiText {
    placeholder: "Търсене на емотикони…",
    tab_hint: "Tab: търсене на емотикони",
    search: "Отвори таблицата с емотикони",
    frequent: "Често използвани",
    not_found: "Няма намерени емотикони",
    skin_tone: "Цвят на кожата",
    tone_default: "По подразбиране",
    groups: [
        "Емотикони и хора",
        "Животни и природа",
        "Храна и напитки",
        "Пътувания и места",
        "Дейности",
        "Предмети",
        "Символи",
        "Знамена",
    ],
};

const CS: EmojiText = EmojiText {
    placeholder: "Hledat emoji…",
    tab_hint: "Tab: hledat emoji",
    search: "Otevřít mřížku emoji",
    frequent: "Často používané",
    not_found: "Žádné emoji nenalezeny",
    skin_tone: "Barva pleti",
    tone_default: "Výchozí",
    groups: [
        "Smajlíci a lidé",
        "Zvířata a příroda",
        "Jídlo a pití",
        "Cestování a místa",
        "Aktivity",
        "Předměty",
        "Symboly",
        "Vlajky",
    ],
};

const DA: EmojiText = EmojiText {
    placeholder: "Søg efter emoji…",
    tab_hint: "Tab: søg efter emoji",
    search: "Åbn emoji-gitteret",
    frequent: "Ofte brugte",
    not_found: "Ingen emoji fundet",
    skin_tone: "Hudfarve",
    tone_default: "Standard",
    groups: [
        "Smileys og personer",
        "Dyr og natur",
        "Mad og drikke",
        "Rejser og steder",
        "Aktiviteter",
        "Objekter",
        "Symboler",
        "Flag",
    ],
};

const DE: EmojiText = EmojiText {
    placeholder: "Emoji suchen…",
    tab_hint: "Tab: Emoji suchen",
    search: "Emoji-Raster öffnen",
    frequent: "Häufig verwendet",
    not_found: "Keine Emoji gefunden",
    skin_tone: "Hautfarbe",
    tone_default: "Standard",
    groups: [
        "Smileys und Personen",
        "Tiere und Natur",
        "Essen und Trinken",
        "Reisen und Orte",
        "Aktivitäten",
        "Objekte",
        "Symbole",
        "Flaggen",
    ],
};

const EL: EmojiText = EmojiText {
    placeholder: "Αναζήτηση emoji…",
    tab_hint: "Tab: αναζήτηση emoji",
    search: "Άνοιγμα πλέγματος emoji",
    frequent: "Συχνά χρησιμοποιούμενα",
    not_found: "Δεν βρέθηκαν emoji",
    skin_tone: "Τόνος δέρματος",
    tone_default: "Προεπιλογή",
    groups: [
        "Φατσούλες και άνθρωποι",
        "Ζώα και φύση",
        "Φαγητό και ποτό",
        "Ταξίδια και μέρη",
        "Δραστηριότητες",
        "Αντικείμενα",
        "Σύμβολα",
        "Σημαίες",
    ],
};

const EN: EmojiText = EmojiText {
    placeholder: "Search emoji…",
    tab_hint: "Tab: search emoji",
    search: "Open the emoji grid",
    frequent: "Frequently used",
    not_found: "No emoji found",
    skin_tone: "Skin tone",
    tone_default: "Default",
    groups: [
        "Smileys & people",
        "Animals & nature",
        "Food & drink",
        "Travel & places",
        "Activities",
        "Objects",
        "Symbols",
        "Flags",
    ],
};

const ES: EmojiText = EmojiText {
    placeholder: "Buscar emojis…",
    tab_hint: "Tab: buscar emojis",
    search: "Abrir la cuadrícula de emojis",
    frequent: "Usados con frecuencia",
    not_found: "No se han encontrado emojis",
    skin_tone: "Tono de piel",
    tone_default: "Predeterminado",
    groups: [
        "Emoticonos y personas",
        "Animales y naturaleza",
        "Comida y bebida",
        "Viajes y lugares",
        "Actividades",
        "Objetos",
        "Símbolos",
        "Banderas",
    ],
};

const ET: EmojiText = EmojiText {
    placeholder: "Otsi emojisid…",
    tab_hint: "Tab: otsi emojisid",
    search: "Ava emojide ruudustik",
    frequent: "Sageli kasutatud",
    not_found: "Emojisid ei leitud",
    skin_tone: "Nahatoon",
    tone_default: "Vaikimisi",
    groups: [
        "Emotikonid ja inimesed",
        "Loomad ja loodus",
        "Toit ja jook",
        "Reisimine ja kohad",
        "Tegevused",
        "Objektid",
        "Sümbolid",
        "Lipud",
    ],
};

const FI: EmojiText = EmojiText {
    placeholder: "Hae emojeja…",
    tab_hint: "Tab: hae emojeja",
    search: "Avaa emojiruudukko",
    frequent: "Usein käytetyt",
    not_found: "Emojeja ei löytynyt",
    skin_tone: "Ihonväri",
    tone_default: "Oletus",
    groups: [
        "Hymiöt ja ihmiset",
        "Eläimet ja luonto",
        "Ruoka ja juoma",
        "Matkailu ja paikat",
        "Toiminta",
        "Esineet",
        "Symbolit",
        "Liput",
    ],
};

const FR: EmojiText = EmojiText {
    placeholder: "Rechercher des emoji…",
    tab_hint: "Tab : rechercher des emoji",
    search: "Ouvrir la grille des emoji",
    frequent: "Fréquemment utilisés",
    not_found: "Aucun emoji trouvé",
    skin_tone: "Couleur de peau",
    tone_default: "Par défaut",
    groups: [
        "Smileys et personnes",
        "Animaux et nature",
        "Nourriture et boissons",
        "Voyages et lieux",
        "Activités",
        "Objets",
        "Symboles",
        "Drapeaux",
    ],
};

const GA: EmojiText = EmojiText {
    placeholder: "Cuardaigh emoji…",
    tab_hint: "Tab: cuardaigh emoji",
    search: "Oscail greille na n-emoji",
    frequent: "Úsáidte go minic",
    not_found: "Níor aimsíodh aon emoji",
    skin_tone: "Ton craicinn",
    tone_default: "Réamhshocrú",
    groups: [
        "Straoiseoga agus daoine",
        "Ainmhithe agus an nádúr",
        "Bia agus deoch",
        "Taisteal agus áiteanna",
        "Gníomhaíochtaí",
        "Nithe",
        "Siombailí",
        "Bratacha",
    ],
};

const HR: EmojiText = EmojiText {
    placeholder: "Traži emojije…",
    tab_hint: "Tab: traži emojije",
    search: "Otvori rešetku emojija",
    frequent: "Često korišteni",
    not_found: "Nije pronađen nijedan emoji",
    skin_tone: "Boja kože",
    tone_default: "Zadano",
    groups: [
        "Smajlići i ljudi",
        "Životinje i priroda",
        "Hrana i piće",
        "Putovanja i mjesta",
        "Aktivnosti",
        "Predmeti",
        "Simboli",
        "Zastave",
    ],
};

const HU: EmojiText = EmojiText {
    placeholder: "Emojik keresése…",
    tab_hint: "Tab: emojik keresése",
    search: "Emojirács megnyitása",
    frequent: "Gyakran használt",
    not_found: "Nincs találat",
    skin_tone: "Bőrszín",
    tone_default: "Alapértelmezett",
    groups: [
        "Hangulatjelek és emberek",
        "Állatok és természet",
        "Étel és ital",
        "Utazás és helyek",
        "Tevékenységek",
        "Tárgyak",
        "Szimbólumok",
        "Zászlók",
    ],
};

const IT: EmojiText = EmojiText {
    placeholder: "Cerca emoji…",
    tab_hint: "Tab: cerca emoji",
    search: "Apri la griglia delle emoji",
    frequent: "Usate spesso",
    not_found: "Nessuna emoji trovata",
    skin_tone: "Tono della pelle",
    tone_default: "Predefinito",
    groups: [
        "Faccine e persone",
        "Animali e natura",
        "Cibo e bevande",
        "Viaggi e luoghi",
        "Attività",
        "Oggetti",
        "Simboli",
        "Bandiere",
    ],
};

const LT: EmojiText = EmojiText {
    placeholder: "Ieškoti jaustukų…",
    tab_hint: "Tab: ieškoti jaustukų",
    search: "Atverti jaustukų tinklelį",
    frequent: "Dažnai naudojami",
    not_found: "Jaustukų nerasta",
    skin_tone: "Odos spalva",
    tone_default: "Numatytasis",
    groups: [
        "Šypsenėlės ir žmonės",
        "Gyvūnai ir gamta",
        "Maistas ir gėrimai",
        "Kelionės ir vietos",
        "Veikla",
        "Daiktai",
        "Simboliai",
        "Vėliavos",
    ],
};

const LV: EmojiText = EmojiText {
    placeholder: "Meklēt emocijzīmes…",
    tab_hint: "Tab: meklēt emocijzīmes",
    search: "Atvērt emocijzīmju režģi",
    frequent: "Bieži lietotās",
    not_found: "Nav atrasta neviena emocijzīme",
    skin_tone: "Ādas tonis",
    tone_default: "Noklusējums",
    groups: [
        "Smaidiņi un cilvēki",
        "Dzīvnieki un daba",
        "Ēdieni un dzērieni",
        "Ceļojumi un vietas",
        "Aktivitātes",
        "Objekti",
        "Simboli",
        "Karogi",
    ],
};

const MT: EmojiText = EmojiText {
    placeholder: "Fittex emoji…",
    tab_hint: "Tab: fittex emoji",
    search: "Iftaħ il-grilja tal-emoji",
    frequent: "Użati spiss",
    not_found: "Ma nstab l-ebda emoji",
    skin_tone: "Kulur tal-ġilda",
    tone_default: "Default",
    groups: [
        "Smileys u nies",
        "Annimali u natura",
        "Ikel u xorb",
        "Vjaġġi u postijiet",
        "Attivitajiet",
        "Oġġetti",
        "Simboli",
        "Bnadar",
    ],
};

const NL: EmojiText = EmojiText {
    placeholder: "Emoji zoeken…",
    tab_hint: "Tab: emoji zoeken",
    search: "Emojiraster openen",
    frequent: "Vaak gebruikt",
    not_found: "Geen emoji gevonden",
    skin_tone: "Huidskleur",
    tone_default: "Standaard",
    groups: [
        "Smileys en mensen",
        "Dieren en natuur",
        "Eten en drinken",
        "Reizen en plaatsen",
        "Activiteiten",
        "Objecten",
        "Symbolen",
        "Vlaggen",
    ],
};

const PL: EmojiText = EmojiText {
    placeholder: "Szukaj emoji…",
    tab_hint: "Tab: szukaj emoji",
    search: "Otwórz siatkę emoji",
    frequent: "Często używane",
    not_found: "Nie znaleziono emoji",
    skin_tone: "Kolor skóry",
    tone_default: "Domyślny",
    groups: [
        "Buźki i ludzie",
        "Zwierzęta i przyroda",
        "Jedzenie i picie",
        "Podróże i miejsca",
        "Aktywności",
        "Przedmioty",
        "Symbole",
        "Flagi",
    ],
};

const PT: EmojiText = EmojiText {
    placeholder: "Pesquisar emojis…",
    tab_hint: "Tab: pesquisar emojis",
    search: "Abrir a grelha de emojis",
    frequent: "Usados frequentemente",
    not_found: "Nenhum emoji encontrado",
    skin_tone: "Tom de pele",
    tone_default: "Predefinido",
    groups: [
        "Smileys e pessoas",
        "Animais e natureza",
        "Comida e bebida",
        "Viagens e locais",
        "Atividades",
        "Objetos",
        "Símbolos",
        "Bandeiras",
    ],
};

const RO: EmojiText = EmojiText {
    placeholder: "Caută emoji…",
    tab_hint: "Tab: caută emoji",
    search: "Deschide grila de emoji",
    frequent: "Folosite des",
    not_found: "Niciun emoji găsit",
    skin_tone: "Nuanța pielii",
    tone_default: "Implicit",
    groups: [
        "Emoticoane și persoane",
        "Animale și natură",
        "Mâncare și băutură",
        "Călătorii și locuri",
        "Activități",
        "Obiecte",
        "Simboluri",
        "Steaguri",
    ],
};

const SK: EmojiText = EmojiText {
    placeholder: "Hľadať emoji…",
    tab_hint: "Tab: hľadať emoji",
    search: "Otvoriť mriežku emoji",
    frequent: "Často používané",
    not_found: "Nenašli sa žiadne emoji",
    skin_tone: "Farba pleti",
    tone_default: "Predvolené",
    groups: [
        "Smajlíky a ľudia",
        "Zvieratá a príroda",
        "Jedlo a nápoje",
        "Cestovanie a miesta",
        "Aktivity",
        "Predmety",
        "Symboly",
        "Vlajky",
    ],
};

const SL: EmojiText = EmojiText {
    placeholder: "Išči čustvenčke…",
    tab_hint: "Tab: išči čustvenčke",
    search: "Odpri mrežo čustvenčkov",
    frequent: "Pogosto uporabljeni",
    not_found: "Ni najdenih čustvenčkov",
    skin_tone: "Barva kože",
    tone_default: "Privzeto",
    groups: [
        "Smeški in ljudje",
        "Živali in narava",
        "Hrana in pijača",
        "Potovanja in kraji",
        "Dejavnosti",
        "Predmeti",
        "Simboli",
        "Zastave",
    ],
};

const SV: EmojiText = EmojiText {
    placeholder: "Sök emoji…",
    tab_hint: "Tab: sök emoji",
    search: "Öppna emojirutnätet",
    frequent: "Används ofta",
    not_found: "Inga emoji hittades",
    skin_tone: "Hudton",
    tone_default: "Standard",
    groups: [
        "Smileys och personer",
        "Djur och natur",
        "Mat och dryck",
        "Resor och platser",
        "Aktiviteter",
        "Föremål",
        "Symboler",
        "Flaggor",
    ],
};
