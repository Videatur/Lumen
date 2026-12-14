//! Text and trigger keywords of the stocks panel, in every language.
//!
//! Kept next to the feature (like the flights) so that a missing language
//! is a compile error in one place. Keywords are lower case.

use crate::i18n::{self, Lang};

/// The stocks panel's text in one language.
#[derive(Debug)]
pub struct StockText {
    /// Section of the row ("Azioni").
    pub section: &'static str,
    pub loading: &'static str,
    pub not_found: &'static str,
    pub unavailable: &'static str,
    /// The market is trading now.
    pub market_open: &'static str,
    pub market_closed: &'static str,
    /// The day's opening price.
    pub open_price: &'static str,
    /// The day's highest price.
    pub high: &'static str,
    pub low: &'static str,
    pub volume: &'static str,
    /// Price/earnings ratio.
    pub pe: &'static str,
    pub high_52w: &'static str,
    pub low_52w: &'static str,
    /// Average daily volume (last three months).
    pub avg_volume: &'static str,
    /// The link to the quote page.
    pub see_more: &'static str,
    /// Label of the data credit.
    pub data: &'static str,
    /// Words that may come before or after a symbol or company
    /// (`azioni apple`, `aapl stock`).
    pub prefixes: &'static [&'static str],
}

/// The text of the active language.
pub fn text() -> &'static StockText {
    of(i18n::lang())
}

/// The keywords to try: the active language, then English.
pub(super) fn keyword_texts() -> impl Iterator<Item = &'static StockText> {
    let active = i18n::lang();
    std::iter::once(of(active)).chain((active != Lang::En).then(|| of(Lang::En)))
}

pub fn of(lang: Lang) -> &'static StockText {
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

const BG: StockText = StockText {
    section: "Акции",
    loading: "Търсене на акцията…",
    not_found: "Акцията не е намерена",
    unavailable: "Котировката не е налична",
    market_open: "Отворен",
    market_closed: "Затворен",
    open_price: "Отваряне",
    high: "Макс.",
    low: "Мин.",
    volume: "Обем",
    pe: "P/E",
    high_52w: "Макс. 52 седм.",
    low_52w: "Мин. 52 седм.",
    avg_volume: "Ср. обем",
    see_more: "Вижте повече в Yahoo Finance",
    data: "Данни",
    prefixes: &["акции", "акция"],
};

const CS: StockText = StockText {
    section: "Akcie",
    loading: "Hledání akcie…",
    not_found: "Akcie nenalezena",
    unavailable: "Kurz není k dispozici",
    market_open: "Otevřeno",
    market_closed: "Zavřeno",
    open_price: "Otevření",
    high: "Max.",
    low: "Min.",
    volume: "Objem",
    pe: "P/E",
    high_52w: "Max. 52 t.",
    low_52w: "Min. 52 t.",
    avg_volume: "Prům. objem",
    see_more: "Více na Yahoo Finance",
    data: "Data",
    prefixes: &["akcie", "akcii"],
};

const DA: StockText = StockText {
    section: "Aktier",
    loading: "Søger efter aktien…",
    not_found: "Aktien blev ikke fundet",
    unavailable: "Kursen er ikke tilgængelig",
    market_open: "Åben",
    market_closed: "Lukket",
    open_price: "Åbning",
    high: "Høj",
    low: "Lav",
    volume: "Volumen",
    pe: "P/E",
    high_52w: "52 u. høj",
    low_52w: "52 u. lav",
    avg_volume: "Gns. volumen",
    see_more: "Se mere på Yahoo Finance",
    data: "Data",
    prefixes: &["aktie", "aktier", "aktiekurs"],
};

const DE: StockText = StockText {
    section: "Aktien",
    loading: "Aktie wird gesucht…",
    not_found: "Aktie nicht gefunden",
    unavailable: "Kurs nicht verfügbar",
    market_open: "Geöffnet",
    market_closed: "Geschlossen",
    open_price: "Eröffnung",
    high: "Hoch",
    low: "Tief",
    volume: "Volumen",
    pe: "KGV",
    high_52w: "52-W-Hoch",
    low_52w: "52-W-Tief",
    avg_volume: "Ø Volumen",
    see_more: "Mehr bei Yahoo Finance",
    data: "Daten",
    prefixes: &["aktie", "aktien", "aktienkurs"],
};

const EL: StockText = StockText {
    section: "Μετοχές",
    loading: "Αναζήτηση μετοχής…",
    not_found: "Η μετοχή δεν βρέθηκε",
    unavailable: "Η τιμή δεν είναι διαθέσιμη",
    market_open: "Ανοιχτή",
    market_closed: "Κλειστή",
    open_price: "Άνοιγμα",
    high: "Υψηλό",
    low: "Χαμηλό",
    volume: "Όγκος",
    pe: "P/E",
    high_52w: "Υψηλό 52 εβδ.",
    low_52w: "Χαμηλό 52 εβδ.",
    avg_volume: "Μέσος όγκος",
    see_more: "Περισσότερα στο Yahoo Finance",
    data: "Δεδομένα",
    prefixes: &["μετοχή", "μετοχές", "μετοχη", "μετοχες"],
};

const EN: StockText = StockText {
    section: "Stocks",
    loading: "Looking up the stock…",
    not_found: "Stock not found",
    unavailable: "Quote not available",
    market_open: "Open",
    market_closed: "Closed",
    open_price: "Open",
    high: "High",
    low: "Low",
    volume: "Vol",
    pe: "P/E",
    high_52w: "52W high",
    low_52w: "52W low",
    avg_volume: "Avg vol",
    see_more: "See more on Yahoo Finance",
    data: "Data",
    prefixes: &["stock", "stocks", "ticker"],
};

const ES: StockText = StockText {
    section: "Acciones",
    loading: "Buscando la acción…",
    not_found: "Acción no encontrada",
    unavailable: "Cotización no disponible",
    market_open: "Abierto",
    market_closed: "Cerrado",
    open_price: "Apertura",
    high: "Máx.",
    low: "Mín.",
    volume: "Volumen",
    pe: "PER",
    high_52w: "Máx. 52 sem.",
    low_52w: "Mín. 52 sem.",
    avg_volume: "Vol. medio",
    see_more: "Ver más en Yahoo Finance",
    data: "Datos",
    prefixes: &["acciones", "acción", "accion", "cotización", "cotizacion"],
};

const ET: StockText = StockText {
    section: "Aktsiad",
    loading: "Aktsia otsimine…",
    not_found: "Aktsiat ei leitud",
    unavailable: "Hind pole saadaval",
    market_open: "Avatud",
    market_closed: "Suletud",
    open_price: "Avamine",
    high: "Kõrgeim",
    low: "Madalaim",
    volume: "Maht",
    pe: "P/E",
    high_52w: "52 n kõrgeim",
    low_52w: "52 n madalaim",
    avg_volume: "Keskm. maht",
    see_more: "Vaata lähemalt Yahoo Finance’is",
    data: "Andmed",
    prefixes: &["aktsia", "aktsiad"],
};

const FI: StockText = StockText {
    section: "Osakkeet",
    loading: "Haetaan osaketta…",
    not_found: "Osaketta ei löytynyt",
    unavailable: "Kurssi ei ole saatavilla",
    market_open: "Avoinna",
    market_closed: "Suljettu",
    open_price: "Avaus",
    high: "Ylin",
    low: "Alin",
    volume: "Vaihto",
    pe: "P/E",
    high_52w: "52 vk ylin",
    low_52w: "52 vk alin",
    avg_volume: "Keskim. vaihto",
    see_more: "Lisää Yahoo Financessa",
    data: "Tiedot",
    prefixes: &["osake", "osakkeet", "osakekurssi"],
};

const FR: StockText = StockText {
    section: "Actions",
    loading: "Recherche de l’action…",
    not_found: "Action introuvable",
    unavailable: "Cours non disponible",
    market_open: "Ouvert",
    market_closed: "Fermé",
    open_price: "Ouverture",
    high: "Haut",
    low: "Bas",
    volume: "Volume",
    pe: "PER",
    high_52w: "Haut 52 sem.",
    low_52w: "Bas 52 sem.",
    avg_volume: "Vol. moyen",
    see_more: "En savoir plus sur Yahoo Finance",
    data: "Données",
    prefixes: &["action", "actions", "bourse"],
};

const GA: StockText = StockText {
    section: "Stoic",
    loading: "Ag cuardach an stoic…",
    not_found: "Níor aimsíodh an stoc",
    unavailable: "Níl an praghas ar fáil",
    market_open: "Oscailte",
    market_closed: "Dúnta",
    open_price: "Oscailt",
    high: "Ard",
    low: "Íseal",
    volume: "Méid",
    pe: "P/E",
    high_52w: "Ard 52 s.",
    low_52w: "Íseal 52 s.",
    avg_volume: "Méid mheánach",
    see_more: "Tuilleadh ar Yahoo Finance",
    data: "Sonraí",
    prefixes: &["stoc", "stoic", "scair", "scaireanna"],
};

const HR: StockText = StockText {
    section: "Dionice",
    loading: "Traženje dionice…",
    not_found: "Dionica nije pronađena",
    unavailable: "Cijena nije dostupna",
    market_open: "Otvoreno",
    market_closed: "Zatvoreno",
    open_price: "Otvaranje",
    high: "Najviša",
    low: "Najniža",
    volume: "Volumen",
    pe: "P/E",
    high_52w: "Najviša 52 tj.",
    low_52w: "Najniža 52 tj.",
    avg_volume: "Prosj. volumen",
    see_more: "Više na Yahoo Financeu",
    data: "Podaci",
    prefixes: &["dionica", "dionice"],
};

const HU: StockText = StockText {
    section: "Részvények",
    loading: "Részvény keresése…",
    not_found: "A részvény nem található",
    unavailable: "Az árfolyam nem érhető el",
    market_open: "Nyitva",
    market_closed: "Zárva",
    open_price: "Nyitó",
    high: "Max.",
    low: "Min.",
    volume: "Forgalom",
    pe: "P/E",
    high_52w: "52 hetes max.",
    low_52w: "52 hetes min.",
    avg_volume: "Átl. forgalom",
    see_more: "Továbbiak a Yahoo Finance-en",
    data: "Adatok",
    prefixes: &["részvény", "reszveny", "árfolyam", "arfolyam"],
};

const IT: StockText = StockText {
    section: "Azioni",
    loading: "Ricerca del titolo…",
    not_found: "Titolo non trovato",
    unavailable: "Quotazione non disponibile",
    market_open: "Aperto",
    market_closed: "Chiuso",
    open_price: "Apertura",
    high: "Max",
    low: "Min",
    volume: "Vol.",
    pe: "P/E",
    high_52w: "Max 52 sett.",
    low_52w: "Min 52 sett.",
    avg_volume: "Vol. medio",
    see_more: "Vedi di più su Yahoo Finance",
    data: "Dati",
    prefixes: &["azioni", "azione", "quotazione"],
};

const LT: StockText = StockText {
    section: "Akcijos",
    loading: "Ieškoma akcijos…",
    not_found: "Akcija nerasta",
    unavailable: "Kaina neprieinama",
    market_open: "Atvira",
    market_closed: "Uždaryta",
    open_price: "Atidarymas",
    high: "Aukščiausia",
    low: "Žemiausia",
    volume: "Apyvarta",
    pe: "P/E",
    high_52w: "52 sav. aukšč.",
    low_52w: "52 sav. žem.",
    avg_volume: "Vid. apyvarta",
    see_more: "Daugiau „Yahoo Finance“",
    data: "Duomenys",
    prefixes: &["akcijos", "akcija"],
};

const LV: StockText = StockText {
    section: "Akcijas",
    loading: "Meklē akciju…",
    not_found: "Akcija nav atrasta",
    unavailable: "Cena nav pieejama",
    market_open: "Atvērts",
    market_closed: "Slēgts",
    open_price: "Atvēršana",
    high: "Augstākā",
    low: "Zemākā",
    volume: "Apjoms",
    pe: "P/E",
    high_52w: "52 ned. augst.",
    low_52w: "52 ned. zem.",
    avg_volume: "Vid. apjoms",
    see_more: "Vairāk Yahoo Finance",
    data: "Dati",
    prefixes: &["akcijas", "akcija"],
};

const MT: StockText = StockText {
    section: "Ishma",
    loading: "Qed infittex l-ishma…",
    not_found: "L-ishma ma nstabitx",
    unavailable: "Il-prezz mhux disponibbli",
    market_open: "Miftuħ",
    market_closed: "Magħluq",
    open_price: "Ftuħ",
    high: "Għoli",
    low: "Baxx",
    volume: "Volum",
    pe: "P/E",
    high_52w: "Għoli 52 ġm.",
    low_52w: "Baxx 52 ġm.",
    avg_volume: "Volum medju",
    see_more: "Aktar fuq Yahoo Finance",
    data: "Data",
    prefixes: &["ishma", "ishmijiet"],
};

const NL: StockText = StockText {
    section: "Aandelen",
    loading: "Aandeel zoeken…",
    not_found: "Aandeel niet gevonden",
    unavailable: "Koers niet beschikbaar",
    market_open: "Open",
    market_closed: "Gesloten",
    open_price: "Opening",
    high: "Hoog",
    low: "Laag",
    volume: "Volume",
    pe: "K/W",
    high_52w: "52-wk hoog",
    low_52w: "52-wk laag",
    avg_volume: "Gem. volume",
    see_more: "Meer op Yahoo Finance",
    data: "Gegevens",
    prefixes: &["aandeel", "aandelen", "koers"],
};

const PL: StockText = StockText {
    section: "Akcje",
    loading: "Wyszukiwanie akcji…",
    not_found: "Nie znaleziono akcji",
    unavailable: "Notowanie niedostępne",
    market_open: "Otwarta",
    market_closed: "Zamknięta",
    open_price: "Otwarcie",
    high: "Maks.",
    low: "Min.",
    volume: "Wolumen",
    pe: "C/Z",
    high_52w: "Maks. 52 tyg.",
    low_52w: "Min. 52 tyg.",
    avg_volume: "Śr. wolumen",
    see_more: "Więcej w Yahoo Finance",
    data: "Dane",
    prefixes: &["akcje", "akcja", "notowania"],
};

const PT: StockText = StockText {
    section: "Ações",
    loading: "A procurar a ação…",
    not_found: "Ação não encontrada",
    unavailable: "Cotação indisponível",
    market_open: "Aberto",
    market_closed: "Fechado",
    open_price: "Abertura",
    high: "Máx.",
    low: "Mín.",
    volume: "Volume",
    pe: "P/L",
    high_52w: "Máx. 52 sem.",
    low_52w: "Mín. 52 sem.",
    avg_volume: "Vol. médio",
    see_more: "Ver mais no Yahoo Finance",
    data: "Dados",
    prefixes: &["ações", "acoes", "ação", "acao", "cotação", "cotacao"],
};

const RO: StockText = StockText {
    section: "Acțiuni",
    loading: "Se caută acțiunea…",
    not_found: "Acțiunea nu a fost găsită",
    unavailable: "Cotația nu este disponibilă",
    market_open: "Deschis",
    market_closed: "Închis",
    open_price: "Deschidere",
    high: "Max.",
    low: "Min.",
    volume: "Volum",
    pe: "P/E",
    high_52w: "Max. 52 săpt.",
    low_52w: "Min. 52 săpt.",
    avg_volume: "Volum mediu",
    see_more: "Mai multe pe Yahoo Finance",
    data: "Date",
    prefixes: &["acțiuni", "actiuni", "acțiune", "actiune"],
};

const SK: StockText = StockText {
    section: "Akcie",
    loading: "Hľadá sa akcia…",
    not_found: "Akcia sa nenašla",
    unavailable: "Kurz nie je k dispozícii",
    market_open: "Otvorené",
    market_closed: "Zatvorené",
    open_price: "Otvorenie",
    high: "Max.",
    low: "Min.",
    volume: "Objem",
    pe: "P/E",
    high_52w: "Max. 52 t.",
    low_52w: "Min. 52 t.",
    avg_volume: "Priem. objem",
    see_more: "Viac na Yahoo Finance",
    data: "Údaje",
    prefixes: &["akcie", "akcia"],
};

const SL: StockText = StockText {
    section: "Delnice",
    loading: "Iskanje delnice…",
    not_found: "Delnice ni mogoče najti",
    unavailable: "Tečaj ni na voljo",
    market_open: "Odprto",
    market_closed: "Zaprto",
    open_price: "Odpiranje",
    high: "Najvišja",
    low: "Najnižja",
    volume: "Obseg",
    pe: "P/E",
    high_52w: "Najv. 52 t.",
    low_52w: "Najn. 52 t.",
    avg_volume: "Povp. obseg",
    see_more: "Več na Yahoo Finance",
    data: "Podatki",
    prefixes: &["delnica", "delnice"],
};

const SV: StockText = StockText {
    section: "Aktier",
    loading: "Söker aktien…",
    not_found: "Aktien hittades inte",
    unavailable: "Kursen är inte tillgänglig",
    market_open: "Öppen",
    market_closed: "Stängd",
    open_price: "Öppning",
    high: "Högsta",
    low: "Lägsta",
    volume: "Volym",
    pe: "P/E",
    high_52w: "52 v. högsta",
    low_52w: "52 v. lägsta",
    avg_volume: "Snittvolym",
    see_more: "Mer på Yahoo Finance",
    data: "Data",
    prefixes: &["aktie", "aktier", "aktiekurs"],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_are_lower_case() {
        for lang in Lang::ALL {
            let t = of(lang);
            assert!(!t.prefixes.is_empty(), "{lang:?}");
            assert!(
                t.prefixes.iter().all(|p| p.to_lowercase() == *p),
                "{lang:?}"
            );
        }
    }
}
