//! Text of the GIF search, in every language.
//!
//! Kept next to the feature (like the maps) so that a missing language is
//! a compile error in one place. The keywords (`gifs`, `giphy`) are
//! the same in every language: see [`super::KEYWORDS`].

use crate::i18n::{self, Lang};

/// Section of the rows and the tag, the same in every language.
pub const SECTION: &str = "GIF";
/// The attribution GIPHY asks for, shown in the footer of the grid.
pub const ATTRIBUTION: &str = "Powered by GIPHY";

/// The GIF search's text in one language.
#[derive(Debug)]
pub struct GifText {
    /// The search bar while the GIF tag is set.
    pub placeholder: &'static str,
    /// After a keyword: "Tab: cerca GIF".
    pub tab_hint: &'static str,
    /// Subtitle of the row of `gifs gatti`: Enter opens the grid.
    pub search: &'static str,
    /// Heading of the grid while nothing is typed.
    pub trending: &'static str,
    pub loading: &'static str,
    pub not_found: &'static str,
    pub unavailable: &'static str,
    /// HTTP 429: the beta key's hourly allowance is used up.
    pub rate_limited: &'static str,
    /// HTTP 401/403.
    pub invalid_key: &'static str,
    /// The row while no key is set.
    pub no_key: &'static str,
    /// Its subtitle: Enter opens the settings, where to get a key.
    pub no_key_detail: &'static str,
    /// The option of the key, in the settings.
    pub key_label: &'static str,
    /// Enter, in the footer of the grid.
    pub paste: &'static str,
    /// Ctrl+Enter, in the footer of the grid.
    pub copy: &'static str,
    /// The arrow keys, in the footer of the grid.
    pub navigate: &'static str,
}

/// The text of the active language.
pub fn text() -> &'static GifText {
    of(i18n::lang())
}

pub fn of(lang: Lang) -> &'static GifText {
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

const BG: GifText = GifText {
    placeholder: "Търсене на GIF в GIPHY…",
    tab_hint: "Tab: търсене на GIF",
    search: "Търсене на GIF в GIPHY",
    trending: "Популярни",
    loading: "Търсене на GIF…",
    not_found: "Няма намерени GIF",
    unavailable: "GIPHY не е достъпен",
    rate_limited: "Твърде много заявки към GIPHY: опитайте по-късно",
    invalid_key: "Невалиден ключ за GIPHY",
    no_key: "Добавете ключ за GIPHY в настройките",
    no_key_detail: "Enter отваря настройките · безплатен ключ на developers.giphy.com",
    key_label: "Ключ за GIPHY",
    paste: "Постави",
    copy: "Копирай",
    navigate: "←↑↓→ Навигация",
};

const CS: GifText = GifText {
    placeholder: "Hledat GIF na GIPHY…",
    tab_hint: "Tab: hledat GIF",
    search: "Hledat GIF na GIPHY",
    trending: "Populární",
    loading: "Hledání GIF…",
    not_found: "Žádné GIF nenalezeny",
    unavailable: "GIPHY není dostupné",
    rate_limited: "Příliš mnoho požadavků na GIPHY: zkuste to později",
    invalid_key: "Neplatný klíč GIPHY",
    no_key: "Přidejte klíč GIPHY v nastavení",
    no_key_detail: "Enter otevře nastavení · bezplatný klíč na developers.giphy.com",
    key_label: "Klíč GIPHY",
    paste: "Vložit",
    copy: "Kopírovat",
    navigate: "←↑↓→ Navigace",
};

const DA: GifText = GifText {
    placeholder: "Søg efter GIF'er på GIPHY…",
    tab_hint: "Tab: søg efter GIF'er",
    search: "Søg efter GIF'er på GIPHY",
    trending: "Populære",
    loading: "Søger efter GIF'er…",
    not_found: "Ingen GIF'er fundet",
    unavailable: "GIPHY er ikke tilgængelig",
    rate_limited: "For mange forespørgsler til GIPHY: prøv igen senere",
    invalid_key: "Ugyldig GIPHY-nøgle",
    no_key: "Tilføj en GIPHY-nøgle i indstillingerne",
    no_key_detail: "Enter åbner indstillingerne · gratis nøgle på developers.giphy.com",
    key_label: "GIPHY-nøgle",
    paste: "Indsæt",
    copy: "Kopiér",
    navigate: "←↑↓→ Naviger",
};

const DE: GifText = GifText {
    placeholder: "GIFs auf GIPHY suchen…",
    tab_hint: "Tab: GIFs suchen",
    search: "GIFs auf GIPHY suchen",
    trending: "Angesagt",
    loading: "GIFs werden gesucht…",
    not_found: "Keine GIFs gefunden",
    unavailable: "GIPHY ist nicht erreichbar",
    rate_limited: "Zu viele Anfragen an GIPHY: später erneut versuchen",
    invalid_key: "Ungültiger GIPHY-Schlüssel",
    no_key: "GIPHY-Schlüssel in den Einstellungen hinzufügen",
    no_key_detail: "Enter öffnet die Einstellungen · kostenloser Schlüssel auf developers.giphy.com",
    key_label: "GIPHY-Schlüssel",
    paste: "Einfügen",
    copy: "Kopieren",
    navigate: "←↑↓→ Navigieren",
};

const EL: GifText = GifText {
    placeholder: "Αναζήτηση GIF στο GIPHY…",
    tab_hint: "Tab: αναζήτηση GIF",
    search: "Αναζήτηση GIF στο GIPHY",
    trending: "Δημοφιλή",
    loading: "Αναζήτηση GIF…",
    not_found: "Δεν βρέθηκαν GIF",
    unavailable: "Το GIPHY δεν είναι διαθέσιμο",
    rate_limited: "Πάρα πολλά αιτήματα στο GIPHY: δοκιμάστε αργότερα",
    invalid_key: "Μη έγκυρο κλειδί GIPHY",
    no_key: "Προσθέστε κλειδί GIPHY στις ρυθμίσεις",
    no_key_detail: "Το Enter ανοίγει τις ρυθμίσεις · δωρεάν κλειδί στο developers.giphy.com",
    key_label: "Κλειδί GIPHY",
    paste: "Επικόλληση",
    copy: "Αντιγραφή",
    navigate: "←↑↓→ Πλοήγηση",
};

const EN: GifText = GifText {
    placeholder: "Search GIFs on GIPHY…",
    tab_hint: "Tab: search GIFs",
    search: "Search GIFs on GIPHY",
    trending: "Trending",
    loading: "Searching GIFs…",
    not_found: "No GIFs found",
    unavailable: "GIPHY is unavailable",
    rate_limited: "Too many requests to GIPHY: try again later",
    invalid_key: "Invalid GIPHY key",
    no_key: "Add a GIPHY key in the settings",
    no_key_detail: "Enter opens the settings · free key at developers.giphy.com",
    key_label: "GIPHY key",
    paste: "Paste",
    copy: "Copy",
    navigate: "←↑↓→ Navigate",
};

const ES: GifText = GifText {
    placeholder: "Buscar GIF en GIPHY…",
    tab_hint: "Tab: buscar GIF",
    search: "Buscar GIF en GIPHY",
    trending: "Tendencias",
    loading: "Buscando GIF…",
    not_found: "No se encontraron GIF",
    unavailable: "GIPHY no está disponible",
    rate_limited: "Demasiadas solicitudes a GIPHY: inténtalo más tarde",
    invalid_key: "Clave de GIPHY no válida",
    no_key: "Añade una clave de GIPHY en los ajustes",
    no_key_detail: "Enter abre los ajustes · clave gratuita en developers.giphy.com",
    key_label: "Clave de GIPHY",
    paste: "Pegar",
    copy: "Copiar",
    navigate: "←↑↓→ Navegar",
};

const ET: GifText = GifText {
    placeholder: "Otsi GIF-e GIPHY-st…",
    tab_hint: "Tab: otsi GIF-e",
    search: "Otsi GIF-e GIPHY-st",
    trending: "Populaarsed",
    loading: "GIF-ide otsimine…",
    not_found: "GIF-e ei leitud",
    unavailable: "GIPHY pole saadaval",
    rate_limited: "Liiga palju päringuid GIPHY-le: proovi hiljem uuesti",
    invalid_key: "Vigane GIPHY võti",
    no_key: "Lisa seadetes GIPHY võti",
    no_key_detail: "Enter avab seaded · tasuta võti aadressil developers.giphy.com",
    key_label: "GIPHY võti",
    paste: "Kleebi",
    copy: "Kopeeri",
    navigate: "←↑↓→ Liigu",
};

const FI: GifText = GifText {
    placeholder: "Hae GIF-kuvia GIPHYstä…",
    tab_hint: "Tab: hae GIF-kuvia",
    search: "Hae GIF-kuvia GIPHYstä",
    trending: "Suositut",
    loading: "Haetaan GIF-kuvia…",
    not_found: "GIF-kuvia ei löytynyt",
    unavailable: "GIPHY ei ole käytettävissä",
    rate_limited: "Liikaa pyyntöjä GIPHYyn: yritä myöhemmin uudelleen",
    invalid_key: "Virheellinen GIPHY-avain",
    no_key: "Lisää GIPHY-avain asetuksissa",
    no_key_detail: "Enter avaa asetukset · ilmainen avain osoitteessa developers.giphy.com",
    key_label: "GIPHY-avain",
    paste: "Liitä",
    copy: "Kopioi",
    navigate: "←↑↓→ Siirry",
};

const FR: GifText = GifText {
    placeholder: "Rechercher des GIF sur GIPHY…",
    tab_hint: "Tab : rechercher des GIF",
    search: "Rechercher des GIF sur GIPHY",
    trending: "Tendances",
    loading: "Recherche de GIF…",
    not_found: "Aucun GIF trouvé",
    unavailable: "GIPHY est indisponible",
    rate_limited: "Trop de requêtes vers GIPHY : réessayez plus tard",
    invalid_key: "Clé GIPHY non valide",
    no_key: "Ajoutez une clé GIPHY dans les réglages",
    no_key_detail: "Entrée ouvre les réglages · clé gratuite sur developers.giphy.com",
    key_label: "Clé GIPHY",
    paste: "Coller",
    copy: "Copier",
    navigate: "←↑↓→ Naviguer",
};

const GA: GifText = GifText {
    placeholder: "Cuardaigh GIFanna ar GIPHY…",
    tab_hint: "Tab: cuardaigh GIFanna",
    search: "Cuardaigh GIFanna ar GIPHY",
    trending: "Treochtaí",
    loading: "GIFanna á gcuardach…",
    not_found: "Níor aimsíodh GIFanna",
    unavailable: "Níl GIPHY ar fáil",
    rate_limited: "An iomarca iarratas chuig GIPHY: bain triail eile as ar ball",
    invalid_key: "Eochair GIPHY neamhbhailí",
    no_key: "Cuir eochair GIPHY leis sna socruithe",
    no_key_detail: "Osclaíonn Enter na socruithe · eochair saor in aisce ag developers.giphy.com",
    key_label: "Eochair GIPHY",
    paste: "Greamaigh",
    copy: "Cóipeáil",
    navigate: "←↑↓→ Nascleanúint",
};

const HR: GifText = GifText {
    placeholder: "Traži GIF-ove na GIPHY-ju…",
    tab_hint: "Tab: traži GIF-ove",
    search: "Traži GIF-ove na GIPHY-ju",
    trending: "Popularno",
    loading: "Traženje GIF-ova…",
    not_found: "Nema pronađenih GIF-ova",
    unavailable: "GIPHY nije dostupan",
    rate_limited: "Previše zahtjeva prema GIPHY-ju: pokušajte kasnije",
    invalid_key: "Nevažeći GIPHY ključ",
    no_key: "Dodajte GIPHY ključ u postavkama",
    no_key_detail: "Enter otvara postavke · besplatan ključ na developers.giphy.com",
    key_label: "GIPHY ključ",
    paste: "Zalijepi",
    copy: "Kopiraj",
    navigate: "←↑↓→ Kretanje",
};

const HU: GifText = GifText {
    placeholder: "GIF-ek keresése a GIPHY-n…",
    tab_hint: "Tab: GIF-ek keresése",
    search: "GIF-ek keresése a GIPHY-n",
    trending: "Népszerű",
    loading: "GIF-ek keresése…",
    not_found: "Nincs találat",
    unavailable: "A GIPHY nem érhető el",
    rate_limited: "Túl sok kérés a GIPHY felé: próbálja később",
    invalid_key: "Érvénytelen GIPHY-kulcs",
    no_key: "Adjon meg GIPHY-kulcsot a beállításokban",
    no_key_detail: "Az Enter megnyitja a beállításokat · ingyenes kulcs: developers.giphy.com",
    key_label: "GIPHY-kulcs",
    paste: "Beillesztés",
    copy: "Másolás",
    navigate: "←↑↓→ Navigálás",
};

const IT: GifText = GifText {
    placeholder: "Cerca GIF su GIPHY…",
    tab_hint: "Tab: cerca GIF",
    search: "Cerca GIF su GIPHY",
    trending: "Di tendenza",
    loading: "Ricerca delle GIF…",
    not_found: "Nessuna GIF trovata",
    unavailable: "GIPHY non è raggiungibile",
    rate_limited: "Troppe richieste a GIPHY: riprova più tardi",
    invalid_key: "Chiave GIPHY non valida",
    no_key: "Aggiungi una chiave GIPHY nelle impostazioni",
    no_key_detail: "Invio apre le impostazioni · chiave gratuita su developers.giphy.com",
    key_label: "Chiave GIPHY",
    paste: "Incolla",
    copy: "Copia",
    navigate: "←↑↓→ Naviga",
};

const LT: GifText = GifText {
    placeholder: "Ieškoti GIF GIPHY…",
    tab_hint: "Tab: ieškoti GIF",
    search: "Ieškoti GIF GIPHY",
    trending: "Populiarūs",
    loading: "Ieškoma GIF…",
    not_found: "GIF nerasta",
    unavailable: "GIPHY nepasiekiamas",
    rate_limited: "Per daug užklausų į GIPHY: bandykite vėliau",
    invalid_key: "Netinkamas GIPHY raktas",
    no_key: "Pridėkite GIPHY raktą nustatymuose",
    no_key_detail: "Enter atveria nustatymus · nemokamas raktas developers.giphy.com",
    key_label: "GIPHY raktas",
    paste: "Įklijuoti",
    copy: "Kopijuoti",
    navigate: "←↑↓→ Naršyti",
};

const LV: GifText = GifText {
    placeholder: "Meklēt GIF vietnē GIPHY…",
    tab_hint: "Tab: meklēt GIF",
    search: "Meklēt GIF vietnē GIPHY",
    trending: "Populāri",
    loading: "Meklē GIF…",
    not_found: "GIF nav atrasti",
    unavailable: "GIPHY nav pieejams",
    rate_limited: "Pārāk daudz pieprasījumu GIPHY: mēģiniet vēlāk",
    invalid_key: "Nederīga GIPHY atslēga",
    no_key: "Pievienojiet GIPHY atslēgu iestatījumos",
    no_key_detail: "Enter atver iestatījumus · bezmaksas atslēga developers.giphy.com",
    key_label: "GIPHY atslēga",
    paste: "Ielīmēt",
    copy: "Kopēt",
    navigate: "←↑↓→ Pārvietoties",
};

const MT: GifText = GifText {
    placeholder: "Fittex GIFs fuq GIPHY…",
    tab_hint: "Tab: fittex GIFs",
    search: "Fittex GIFs fuq GIPHY",
    trending: "Popolari",
    loading: "Qed infittxu GIFs…",
    not_found: "Ma nstabu l-ebda GIFs",
    unavailable: "GIPHY mhux disponibbli",
    rate_limited: "Wisq talbiet lil GIPHY: erġa' pprova aktar tard",
    invalid_key: "Ċavetta GIPHY mhix valida",
    no_key: "Żid ċavetta GIPHY fis-settings",
    no_key_detail: "Enter jiftaħ is-settings · ċavetta b'xejn fuq developers.giphy.com",
    key_label: "Ċavetta GIPHY",
    paste: "Waħħal",
    copy: "Ikkopja",
    navigate: "←↑↓→ Innaviga",
};

const NL: GifText = GifText {
    placeholder: "GIF's zoeken op GIPHY…",
    tab_hint: "Tab: GIF's zoeken",
    search: "GIF's zoeken op GIPHY",
    trending: "Trending",
    loading: "GIF's zoeken…",
    not_found: "Geen GIF's gevonden",
    unavailable: "GIPHY is niet beschikbaar",
    rate_limited: "Te veel verzoeken naar GIPHY: probeer het later opnieuw",
    invalid_key: "Ongeldige GIPHY-sleutel",
    no_key: "Voeg een GIPHY-sleutel toe in de instellingen",
    no_key_detail: "Enter opent de instellingen · gratis sleutel op developers.giphy.com",
    key_label: "GIPHY-sleutel",
    paste: "Plakken",
    copy: "Kopiëren",
    navigate: "←↑↓→ Navigeren",
};

const PL: GifText = GifText {
    placeholder: "Szukaj GIF-ów w GIPHY…",
    tab_hint: "Tab: szukaj GIF-ów",
    search: "Szukaj GIF-ów w GIPHY",
    trending: "Popularne",
    loading: "Wyszukiwanie GIF-ów…",
    not_found: "Nie znaleziono GIF-ów",
    unavailable: "GIPHY jest niedostępne",
    rate_limited: "Zbyt wiele żądań do GIPHY: spróbuj później",
    invalid_key: "Nieprawidłowy klucz GIPHY",
    no_key: "Dodaj klucz GIPHY w ustawieniach",
    no_key_detail: "Enter otwiera ustawienia · darmowy klucz na developers.giphy.com",
    key_label: "Klucz GIPHY",
    paste: "Wklej",
    copy: "Kopiuj",
    navigate: "←↑↓→ Nawigacja",
};

const PT: GifText = GifText {
    placeholder: "Pesquisar GIFs no GIPHY…",
    tab_hint: "Tab: pesquisar GIFs",
    search: "Pesquisar GIFs no GIPHY",
    trending: "Tendências",
    loading: "A pesquisar GIFs…",
    not_found: "Nenhum GIF encontrado",
    unavailable: "O GIPHY não está disponível",
    rate_limited: "Demasiados pedidos ao GIPHY: tente mais tarde",
    invalid_key: "Chave do GIPHY inválida",
    no_key: "Adicione uma chave do GIPHY nas definições",
    no_key_detail: "Enter abre as definições · chave gratuita em developers.giphy.com",
    key_label: "Chave do GIPHY",
    paste: "Colar",
    copy: "Copiar",
    navigate: "←↑↓→ Navegar",
};

const RO: GifText = GifText {
    placeholder: "Caută GIF-uri pe GIPHY…",
    tab_hint: "Tab: caută GIF-uri",
    search: "Caută GIF-uri pe GIPHY",
    trending: "În tendințe",
    loading: "Se caută GIF-uri…",
    not_found: "Nu s-au găsit GIF-uri",
    unavailable: "GIPHY nu este disponibil",
    rate_limited: "Prea multe cereri către GIPHY: încercați mai târziu",
    invalid_key: "Cheie GIPHY nevalidă",
    no_key: "Adăugați o cheie GIPHY în setări",
    no_key_detail: "Enter deschide setările · cheie gratuită pe developers.giphy.com",
    key_label: "Cheie GIPHY",
    paste: "Lipește",
    copy: "Copiază",
    navigate: "←↑↓→ Navigare",
};

const SK: GifText = GifText {
    placeholder: "Hľadať GIF na GIPHY…",
    tab_hint: "Tab: hľadať GIF",
    search: "Hľadať GIF na GIPHY",
    trending: "Populárne",
    loading: "Hľadajú sa GIF…",
    not_found: "Nenašli sa žiadne GIF",
    unavailable: "GIPHY nie je dostupné",
    rate_limited: "Príliš veľa požiadaviek na GIPHY: skúste neskôr",
    invalid_key: "Neplatný kľúč GIPHY",
    no_key: "Pridajte kľúč GIPHY v nastaveniach",
    no_key_detail: "Enter otvorí nastavenia · bezplatný kľúč na developers.giphy.com",
    key_label: "Kľúč GIPHY",
    paste: "Vložiť",
    copy: "Kopírovať",
    navigate: "←↑↓→ Navigácia",
};

const SL: GifText = GifText {
    placeholder: "Išči GIF-e na GIPHY…",
    tab_hint: "Tab: išči GIF-e",
    search: "Išči GIF-e na GIPHY",
    trending: "Priljubljeno",
    loading: "Iskanje GIF-ov…",
    not_found: "Ni najdenih GIF-ov",
    unavailable: "GIPHY ni na voljo",
    rate_limited: "Preveč zahtev za GIPHY: poskusite pozneje",
    invalid_key: "Neveljaven ključ GIPHY",
    no_key: "Dodajte ključ GIPHY v nastavitvah",
    no_key_detail: "Enter odpre nastavitve · brezplačen ključ na developers.giphy.com",
    key_label: "Ključ GIPHY",
    paste: "Prilepi",
    copy: "Kopiraj",
    navigate: "←↑↓→ Premikanje",
};

const SV: GifText = GifText {
    placeholder: "Sök GIF:ar på GIPHY…",
    tab_hint: "Tab: sök GIF:ar",
    search: "Sök GIF:ar på GIPHY",
    trending: "Trendande",
    loading: "Söker GIF:ar…",
    not_found: "Inga GIF:ar hittades",
    unavailable: "GIPHY är inte tillgängligt",
    rate_limited: "För många förfrågningar till GIPHY: försök igen senare",
    invalid_key: "Ogiltig GIPHY-nyckel",
    no_key: "Lägg till en GIPHY-nyckel i inställningarna",
    no_key_detail: "Enter öppnar inställningarna · gratis nyckel på developers.giphy.com",
    key_label: "GIPHY-nyckel",
    paste: "Klistra in",
    copy: "Kopiera",
    navigate: "←↑↓→ Navigera",
};
