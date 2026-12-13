//! Text and trigger keywords of the Wikipedia panel, in every language.
//!
//! Kept next to the feature (like the world clock) so that a missing
//! language is a compile error in one place. Keywords are lower case; the
//! longest matching one wins, so `che cos'è` is tried before `cos'è`. A
//! keyword that ends with an apostrophe is elided onto the topic
//! (`qu'est-ce qu'un`).

use crate::i18n::{self, Lang};

/// The Wikipedia panel's text in one language.
#[derive(Debug)]
pub struct WikiText {
    /// Section of the row and name of the source ("Wikipedia").
    pub section: &'static str,
    /// Subtitle while the article is being downloaded.
    pub loading: &'static str,
    pub not_found: &'static str,
    /// "No Wikipedia article for “{}”".
    pub no_article: &'static str,
    pub unavailable: &'static str,
    /// Credit required by the CC BY-SA licence of the text.
    pub attribution: &'static str,
    /// Last line of the panel, opening the article in the browser.
    pub open_article: &'static str,
    /// What Ctrl+Enter does, in the footer.
    pub copy_intro: &'static str,
    /// Words that start a question; the topic follows.
    pub prefixes: &'static [&'static str],
}

/// The text of the active language.
pub fn text() -> &'static WikiText {
    of(i18n::lang())
}

/// The keywords to try: the active language, then English.
pub(super) fn keyword_texts() -> impl Iterator<Item = &'static WikiText> {
    let active = i18n::lang();
    std::iter::once(of(active)).chain((active != Lang::En).then(|| of(Lang::En)))
}

pub fn of(lang: Lang) -> &'static WikiText {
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

const BG: WikiText = WikiText {
    section: "Уикипедия",
    loading: "Търсене в Уикипедия…",
    not_found: "Няма намерена статия",
    no_article: "Няма статия в Уикипедия за „{}“",
    unavailable: "Уикипедия е недостъпна",
    attribution: "От Уикипедия · CC BY-SA",
    open_article: "Отвори цялата статия",
    copy_intro: "Копирай увода",
    prefixes: &[
        "уикипедия",
        "уики",
        "wiki",
        "кой е",
        "коя е",
        "кой беше",
        "какво е",
    ],
};

const CS: WikiText = WikiText {
    section: "Wikipedie",
    loading: "Hledání ve Wikipedii…",
    not_found: "Článek nenalezen",
    no_article: "Ve Wikipedii není článek „{}“",
    unavailable: "Wikipedie není dostupná",
    attribution: "Z Wikipedie · CC BY-SA",
    open_article: "Otevřít celý článek",
    copy_intro: "Kopírovat úvod",
    prefixes: &[
        "wikipedie",
        "wiki",
        "kdo je",
        "kdo byl",
        "kdo byla",
        "co je to",
        "co je",
    ],
};

const DA: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Søger på Wikipedia…",
    not_found: "Ingen artikel fundet",
    no_article: "Ingen Wikipedia-artikel om “{}”",
    unavailable: "Wikipedia er ikke tilgængelig",
    attribution: "Fra Wikipedia · CC BY-SA",
    open_article: "Se hele artiklen",
    copy_intro: "Kopiér indledningen",
    prefixes: &["wikipedia", "wiki", "hvem er", "hvem var", "hvad er"],
};

const DE: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Suche in Wikipedia…",
    not_found: "Kein Artikel gefunden",
    no_article: "Kein Wikipedia-Artikel zu „{}“",
    unavailable: "Wikipedia nicht erreichbar",
    attribution: "Aus Wikipedia · CC BY-SA",
    open_article: "Ganzen Artikel anzeigen",
    copy_intro: "Einleitung kopieren",
    prefixes: &[
        "wikipedia",
        "wiki",
        "wer ist",
        "wer war",
        "was ist",
        "was sind",
        "was war",
    ],
};

const EL: WikiText = WikiText {
    section: "Βικιπαίδεια",
    loading: "Αναζήτηση στη Βικιπαίδεια…",
    not_found: "Δεν βρέθηκε λήμμα",
    no_article: "Κανένα λήμμα της Βικιπαίδειας για «{}»",
    unavailable: "Η Βικιπαίδεια δεν είναι διαθέσιμη",
    attribution: "Από τη Βικιπαίδεια · CC BY-SA",
    open_article: "Δείτε ολόκληρο το λήμμα",
    copy_intro: "Αντιγραφή εισαγωγής",
    prefixes: &[
        "βικιπαίδεια",
        "wiki",
        "ποιος είναι",
        "ποια είναι",
        "ποιος ήταν",
        "ποια ήταν",
        "τι είναι",
    ],
};

const EN: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Searching Wikipedia…",
    not_found: "No article found",
    no_article: "No Wikipedia article for “{}”",
    unavailable: "Wikipedia is unavailable",
    attribution: "From Wikipedia · CC BY-SA",
    open_article: "See full article",
    copy_intro: "Copy introduction",
    prefixes: &[
        "wikipedia",
        "wiki",
        "who is",
        "who was",
        "who's",
        "who are",
        "what is a",
        "what is an",
        "what is",
        "what's",
        "what are",
    ],
};

const ES: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Buscando en Wikipedia…",
    not_found: "No se encontró ningún artículo",
    no_article: "No hay ningún artículo de Wikipedia sobre «{}»",
    unavailable: "Wikipedia no está disponible",
    attribution: "De Wikipedia · CC BY-SA",
    open_article: "Ver artículo completo",
    copy_intro: "Copiar la introducción",
    prefixes: &[
        "wikipedia",
        "wiki",
        "quién es",
        "quien es",
        "quién fue",
        "quien fue",
        "qué es",
        "que es",
        "qué son",
    ],
};

const ET: WikiText = WikiText {
    section: "Vikipeedia",
    loading: "Otsin Vikipeediast…",
    not_found: "Artiklit ei leitud",
    no_article: "Vikipeedias pole artiklit „{}“",
    unavailable: "Vikipeedia pole kättesaadav",
    attribution: "Vikipeediast · CC BY-SA",
    open_article: "Ava kogu artikkel",
    copy_intro: "Kopeeri sissejuhatus",
    prefixes: &[
        "vikipeedia",
        "wikipedia",
        "wiki",
        "kes on",
        "kes oli",
        "mis on",
    ],
};

const FI: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Haetaan Wikipediasta…",
    not_found: "Artikkelia ei löytynyt",
    no_article: "Wikipediassa ei ole artikkelia ”{}”",
    unavailable: "Wikipedia ei ole käytettävissä",
    attribution: "Wikipediasta · CC BY-SA",
    open_article: "Näytä koko artikkeli",
    copy_intro: "Kopioi johdanto",
    prefixes: &[
        "wikipedia",
        "wiki",
        "kuka on",
        "kuka oli",
        "mikä on",
        "mitä on",
    ],
};

const FR: WikiText = WikiText {
    section: "Wikipédia",
    loading: "Recherche sur Wikipédia…",
    not_found: "Aucun article trouvé",
    no_article: "Aucun article de Wikipédia sur « {} »",
    unavailable: "Wikipédia est indisponible",
    attribution: "Extrait de Wikipédia · CC BY-SA",
    open_article: "Voir l'article complet",
    copy_intro: "Copier l'introduction",
    prefixes: &[
        "wikipédia",
        "wikipedia",
        "wiki",
        "qui est",
        "qui était",
        "qu'est-ce que",
        "qu'est-ce qu'",
        "qu'est ce que",
        "c'est quoi",
    ],
};

const GA: WikiText = WikiText {
    section: "Vicipéid",
    loading: "Ag cuardach Vicipéid…",
    not_found: "Níor aimsíodh alt",
    no_article: "Níl alt Vicipéide faoi “{}”",
    unavailable: "Níl Vicipéid ar fáil",
    attribution: "Ó Vicipéid · CC BY-SA",
    open_article: "Féach an t-alt iomlán",
    copy_intro: "Cóipeáil an réamhrá",
    prefixes: &[
        "vicipéid",
        "wikipedia",
        "wiki",
        "cé hé",
        "cé hí",
        "cad é",
        "cad is ea",
    ],
};

const HR: WikiText = WikiText {
    section: "Wikipedija",
    loading: "Pretraživanje Wikipedije…",
    not_found: "Članak nije pronađen",
    no_article: "Na Wikipediji nema članka „{}”",
    unavailable: "Wikipedija nije dostupna",
    attribution: "S Wikipedije · CC BY-SA",
    open_article: "Otvori cijeli članak",
    copy_intro: "Kopiraj uvod",
    prefixes: &["wikipedija", "wiki", "tko je bio", "tko je", "što je"],
};

const HU: WikiText = WikiText {
    section: "Wikipédia",
    loading: "Keresés a Wikipédiában…",
    not_found: "Nincs ilyen szócikk",
    no_article: "Nincs Wikipédia-szócikk erről: „{}”",
    unavailable: "A Wikipédia nem érhető el",
    attribution: "A Wikipédiából · CC BY-SA",
    open_article: "Teljes szócikk megnyitása",
    copy_intro: "Bevezető másolása",
    prefixes: &[
        "wikipédia",
        "wikipedia",
        "wiki",
        "ki az a",
        "ki az",
        "ki volt",
        "mi az a",
        "mi az",
    ],
};

const IT: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Ricerca su Wikipedia…",
    not_found: "Nessuna voce trovata",
    no_article: "Nessuna voce di Wikipedia per «{}»",
    unavailable: "Wikipedia non raggiungibile",
    attribution: "Da Wikipedia · CC BY-SA",
    open_article: "Apri l'articolo completo",
    copy_intro: "Copia l'introduzione",
    prefixes: &[
        "wikipedia",
        "wiki",
        "chi è",
        "chi e",
        "chi era",
        "chi sono",
        "chi erano",
        "che cos'è",
        "che cosa è",
        "che cos'e",
        "cos'è",
        "cos'e",
        "cosa è",
        "cosa sono",
    ],
};

const LT: WikiText = WikiText {
    section: "Vikipedija",
    loading: "Ieškoma Vikipedijoje…",
    not_found: "Straipsnis nerastas",
    no_article: "Vikipedijoje nėra straipsnio „{}“",
    unavailable: "Vikipedija nepasiekiama",
    attribution: "Iš Vikipedijos · CC BY-SA",
    open_article: "Atverti visą straipsnį",
    copy_intro: "Kopijuoti įžangą",
    prefixes: &[
        "vikipedija",
        "wikipedia",
        "wiki",
        "kas yra",
        "kas buvo",
        "kas tai",
    ],
};

const LV: WikiText = WikiText {
    section: "Vikipēdija",
    loading: "Meklē Vikipēdijā…",
    not_found: "Raksts nav atrasts",
    no_article: "Vikipēdijā nav raksta “{}”",
    unavailable: "Vikipēdija nav pieejama",
    attribution: "No Vikipēdijas · CC BY-SA",
    open_article: "Atvērt visu rakstu",
    copy_intro: "Kopēt ievadu",
    prefixes: &["vikipēdija", "wikipedia", "wiki", "kas ir", "kas bija"],
};

const MT: WikiText = WikiText {
    section: "Wikipedija",
    loading: "Qed infittex fil-Wikipedija…",
    not_found: "Ma nstab l-ebda artiklu",
    no_article: "M'hemm l-ebda artiklu tal-Wikipedija dwar “{}”",
    unavailable: "Il-Wikipedija mhix disponibbli",
    attribution: "Mill-Wikipedija · CC BY-SA",
    open_article: "Ara l-artiklu kollu",
    copy_intro: "Ikkopja l-introduzzjoni",
    prefixes: &[
        "wikipedija",
        "wikipedia",
        "wiki",
        "min hu",
        "min hi",
        "x'inhu",
        "x'inhi",
    ],
};

const NL: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Zoeken op Wikipedia…",
    not_found: "Geen artikel gevonden",
    no_article: "Geen Wikipedia-artikel over ‘{}’",
    unavailable: "Wikipedia is niet bereikbaar",
    attribution: "Van Wikipedia · CC BY-SA",
    open_article: "Volledig artikel bekijken",
    copy_intro: "Inleiding kopiëren",
    prefixes: &[
        "wikipedia",
        "wiki",
        "wie is",
        "wie was",
        "wat is een",
        "wat is",
        "wat zijn",
    ],
};

const PL: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Wyszukiwanie w Wikipedii…",
    not_found: "Nie znaleziono artykułu",
    no_article: "Brak artykułu w Wikipedii o „{}”",
    unavailable: "Wikipedia jest niedostępna",
    attribution: "Z Wikipedii · CC BY-SA",
    open_article: "Zobacz cały artykuł",
    copy_intro: "Kopiuj wstęp",
    prefixes: &[
        "wikipedia",
        "wiki",
        "kim jest",
        "kim był",
        "kim była",
        "kto to jest",
        "co to jest",
        "co to",
    ],
};

const PT: WikiText = WikiText {
    section: "Wikipédia",
    loading: "A pesquisar na Wikipédia…",
    not_found: "Nenhum artigo encontrado",
    no_article: "Nenhum artigo da Wikipédia sobre «{}»",
    unavailable: "A Wikipédia não está disponível",
    attribution: "Da Wikipédia · CC BY-SA",
    open_article: "Ver artigo completo",
    copy_intro: "Copiar a introdução",
    prefixes: &[
        "wikipédia",
        "wikipedia",
        "wiki",
        "quem é",
        "quem foi",
        "o que é",
        "o que são",
    ],
};

const RO: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Se caută pe Wikipedia…",
    not_found: "Niciun articol găsit",
    no_article: "Niciun articol Wikipedia despre „{}”",
    unavailable: "Wikipedia nu este disponibilă",
    attribution: "Din Wikipedia · CC BY-SA",
    open_article: "Vezi articolul complet",
    copy_intro: "Copiază introducerea",
    prefixes: &[
        "wikipedia",
        "wiki",
        "cine este",
        "cine e",
        "cine a fost",
        "ce este",
        "ce e",
    ],
};

const SK: WikiText = WikiText {
    section: "Wikipédia",
    loading: "Hľadá sa vo Wikipédii…",
    not_found: "Článok sa nenašiel",
    no_article: "Vo Wikipédii nie je článok „{}“",
    unavailable: "Wikipédia nie je dostupná",
    attribution: "Z Wikipédie · CC BY-SA",
    open_article: "Otvoriť celý článok",
    copy_intro: "Kopírovať úvod",
    prefixes: &[
        "wikipédia",
        "wikipedia",
        "wiki",
        "kto je",
        "kto bol",
        "kto bola",
        "čo je to",
        "čo je",
    ],
};

const SL: WikiText = WikiText {
    section: "Wikipedija",
    loading: "Iskanje v Wikipediji…",
    not_found: "Članka ni mogoče najti",
    no_article: "V Wikipediji ni članka »{}«",
    unavailable: "Wikipedija ni dosegljiva",
    attribution: "Iz Wikipedije · CC BY-SA",
    open_article: "Odpri celoten članek",
    copy_intro: "Kopiraj uvod",
    prefixes: &[
        "wikipedija",
        "wikipedia",
        "wiki",
        "kdo je bil",
        "kdo je",
        "kaj je",
    ],
};

const SV: WikiText = WikiText {
    section: "Wikipedia",
    loading: "Söker på Wikipedia…",
    not_found: "Ingen artikel hittades",
    no_article: "Ingen Wikipedia-artikel om ”{}”",
    unavailable: "Wikipedia är inte tillgängligt",
    attribution: "Från Wikipedia · CC BY-SA",
    open_article: "Visa hela artikeln",
    copy_intro: "Kopiera inledningen",
    prefixes: &["wikipedia", "wiki", "vem är", "vem var", "vad är"],
};
