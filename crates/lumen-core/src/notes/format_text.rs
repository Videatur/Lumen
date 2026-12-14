//! Names of the formatting buttons of the notes window, in every language
//! (shown in their tooltips, next to the shortcut).

use crate::i18n::{self, Lang};

/// The names of the formatting commands.
#[derive(Debug)]
pub struct FormatText {
    pub heading: &'static str,
    /// "Titolo {}": the level goes in the braces.
    pub heading_n: &'static str,
    pub paragraph: &'static str,
    pub bold: &'static str,
    pub italic: &'static str,
    pub strikethrough: &'static str,
    pub code: &'static str,
    pub link: &'static str,
    pub code_block: &'static str,
    pub ordered_list: &'static str,
    pub bullet_list: &'static str,
    pub task_list: &'static str,
    pub quote: &'static str,
}

/// The names in the active language.
pub fn format_text() -> &'static FormatText {
    of(i18n::lang())
}

/// The names in `lang`.
pub fn of(lang: Lang) -> &'static FormatText {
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

const BG: FormatText = FormatText {
    heading: "Заглавие",
    heading_n: "Заглавие {}",
    paragraph: "Обикновен текст",
    bold: "Удебелен",
    italic: "Курсив",
    strikethrough: "Зачертан",
    code: "Код",
    link: "Връзка",
    code_block: "Блок код",
    ordered_list: "Номериран списък",
    bullet_list: "Списък с точки",
    task_list: "Списък със задачи",
    quote: "Цитат",
};

const CS: FormatText = FormatText {
    heading: "Nadpis",
    heading_n: "Nadpis {}",
    paragraph: "Běžný text",
    bold: "Tučné",
    italic: "Kurzíva",
    strikethrough: "Přeškrtnuté",
    code: "Kód",
    link: "Odkaz",
    code_block: "Blok kódu",
    ordered_list: "Číslovaný seznam",
    bullet_list: "Odrážkový seznam",
    task_list: "Seznam úkolů",
    quote: "Citace",
};

const DA: FormatText = FormatText {
    heading: "Overskrift",
    heading_n: "Overskrift {}",
    paragraph: "Normal tekst",
    bold: "Fed",
    italic: "Kursiv",
    strikethrough: "Gennemstreget",
    code: "Kode",
    link: "Link",
    code_block: "Kodeblok",
    ordered_list: "Nummereret liste",
    bullet_list: "Punktliste",
    task_list: "Opgaveliste",
    quote: "Citat",
};

const DE: FormatText = FormatText {
    heading: "Überschrift",
    heading_n: "Überschrift {}",
    paragraph: "Normaler Text",
    bold: "Fett",
    italic: "Kursiv",
    strikethrough: "Durchgestrichen",
    code: "Code",
    link: "Link",
    code_block: "Codeblock",
    ordered_list: "Nummerierte Liste",
    bullet_list: "Aufzählung",
    task_list: "Aufgabenliste",
    quote: "Zitat",
};

const EL: FormatText = FormatText {
    heading: "Επικεφαλίδα",
    heading_n: "Επικεφαλίδα {}",
    paragraph: "Κανονικό κείμενο",
    bold: "Έντονα",
    italic: "Πλάγια",
    strikethrough: "Διακριτή διαγραφή",
    code: "Κώδικας",
    link: "Σύνδεσμος",
    code_block: "Μπλοκ κώδικα",
    ordered_list: "Αριθμημένη λίστα",
    bullet_list: "Λίστα με κουκκίδες",
    task_list: "Λίστα εργασιών",
    quote: "Παράθεση",
};

const EN: FormatText = FormatText {
    heading: "Heading",
    heading_n: "Heading {}",
    paragraph: "Normal text",
    bold: "Bold",
    italic: "Italic",
    strikethrough: "Strikethrough",
    code: "Code",
    link: "Link",
    code_block: "Code block",
    ordered_list: "Ordered list",
    bullet_list: "Bulleted list",
    task_list: "Task list",
    quote: "Quote",
};

const ES: FormatText = FormatText {
    heading: "Título",
    heading_n: "Título {}",
    paragraph: "Texto normal",
    bold: "Negrita",
    italic: "Cursiva",
    strikethrough: "Tachado",
    code: "Código",
    link: "Enlace",
    code_block: "Bloque de código",
    ordered_list: "Lista numerada",
    bullet_list: "Lista con viñetas",
    task_list: "Lista de tareas",
    quote: "Cita",
};

const ET: FormatText = FormatText {
    heading: "Pealkiri",
    heading_n: "Pealkiri {}",
    paragraph: "Tavaline tekst",
    bold: "Paks",
    italic: "Kursiiv",
    strikethrough: "Läbikriipsutatud",
    code: "Kood",
    link: "Link",
    code_block: "Koodiplokk",
    ordered_list: "Nummerdatud loend",
    bullet_list: "Täpploend",
    task_list: "Ülesannete loend",
    quote: "Tsitaat",
};

const FI: FormatText = FormatText {
    heading: "Otsikko",
    heading_n: "Otsikko {}",
    paragraph: "Tavallinen teksti",
    bold: "Lihavointi",
    italic: "Kursiivi",
    strikethrough: "Yliviivaus",
    code: "Koodi",
    link: "Linkki",
    code_block: "Koodilohko",
    ordered_list: "Numeroitu luettelo",
    bullet_list: "Luettelomerkit",
    task_list: "Tehtäväluettelo",
    quote: "Lainaus",
};

const FR: FormatText = FormatText {
    heading: "Titre",
    heading_n: "Titre {}",
    paragraph: "Texte normal",
    bold: "Gras",
    italic: "Italique",
    strikethrough: "Barré",
    code: "Code",
    link: "Lien",
    code_block: "Bloc de code",
    ordered_list: "Liste numérotée",
    bullet_list: "Liste à puces",
    task_list: "Liste de tâches",
    quote: "Citation",
};

const GA: FormatText = FormatText {
    heading: "Ceannteideal",
    heading_n: "Ceannteideal {}",
    paragraph: "Gnáth-théacs",
    bold: "Trom",
    italic: "Iodálach",
    strikethrough: "Líne tríd",
    code: "Cód",
    link: "Nasc",
    code_block: "Bloc cóid",
    ordered_list: "Liosta uimhrithe",
    bullet_list: "Liosta urchar",
    task_list: "Liosta tascanna",
    quote: "Sliocht",
};

const HR: FormatText = FormatText {
    heading: "Naslov",
    heading_n: "Naslov {}",
    paragraph: "Običan tekst",
    bold: "Podebljano",
    italic: "Kurziv",
    strikethrough: "Precrtano",
    code: "Kôd",
    link: "Poveznica",
    code_block: "Blok koda",
    ordered_list: "Numerirani popis",
    bullet_list: "Popis s grafičkim oznakama",
    task_list: "Popis zadataka",
    quote: "Citat",
};

const HU: FormatText = FormatText {
    heading: "Címsor",
    heading_n: "{}. címsor",
    paragraph: "Normál szöveg",
    bold: "Félkövér",
    italic: "Dőlt",
    strikethrough: "Áthúzott",
    code: "Kód",
    link: "Hivatkozás",
    code_block: "Kódblokk",
    ordered_list: "Számozott lista",
    bullet_list: "Felsorolás",
    task_list: "Feladatlista",
    quote: "Idézet",
};

const IT: FormatText = FormatText {
    heading: "Titolo",
    heading_n: "Titolo {}",
    paragraph: "Testo normale",
    bold: "Grassetto",
    italic: "Corsivo",
    strikethrough: "Barrato",
    code: "Codice",
    link: "Link",
    code_block: "Blocco di codice",
    ordered_list: "Elenco numerato",
    bullet_list: "Elenco puntato",
    task_list: "Elenco di attività",
    quote: "Citazione",
};

const LT: FormatText = FormatText {
    heading: "Antraštė",
    heading_n: "Antraštė {}",
    paragraph: "Įprastas tekstas",
    bold: "Paryškinta",
    italic: "Kursyvas",
    strikethrough: "Perbraukta",
    code: "Kodas",
    link: "Nuoroda",
    code_block: "Kodo blokas",
    ordered_list: "Numeruotas sąrašas",
    bullet_list: "Ženklinimo sąrašas",
    task_list: "Užduočių sąrašas",
    quote: "Citata",
};

const LV: FormatText = FormatText {
    heading: "Virsraksts",
    heading_n: "Virsraksts {}",
    paragraph: "Parasts teksts",
    bold: "Treknraksts",
    italic: "Slīpraksts",
    strikethrough: "Pārsvītrots",
    code: "Kods",
    link: "Saite",
    code_block: "Koda bloks",
    ordered_list: "Numurēts saraksts",
    bullet_list: "Aizzīmju saraksts",
    task_list: "Uzdevumu saraksts",
    quote: "Citāts",
};

const MT: FormatText = FormatText {
    heading: "Intestatura",
    heading_n: "Intestatura {}",
    paragraph: "Test normali",
    bold: "Grassett",
    italic: "Korsiv",
    strikethrough: "Ingassat",
    code: "Kodiċi",
    link: "Link",
    code_block: "Blokk tal-kodiċi",
    ordered_list: "Lista nnumerata",
    bullet_list: "Lista b'punti",
    task_list: "Lista ta' kompiti",
    quote: "Kwotazzjoni",
};

const NL: FormatText = FormatText {
    heading: "Kop",
    heading_n: "Kop {}",
    paragraph: "Normale tekst",
    bold: "Vet",
    italic: "Cursief",
    strikethrough: "Doorhalen",
    code: "Code",
    link: "Link",
    code_block: "Codeblok",
    ordered_list: "Genummerde lijst",
    bullet_list: "Lijst met opsommingstekens",
    task_list: "Takenlijst",
    quote: "Citaat",
};

const PL: FormatText = FormatText {
    heading: "Nagłówek",
    heading_n: "Nagłówek {}",
    paragraph: "Zwykły tekst",
    bold: "Pogrubienie",
    italic: "Kursywa",
    strikethrough: "Przekreślenie",
    code: "Kod",
    link: "Link",
    code_block: "Blok kodu",
    ordered_list: "Lista numerowana",
    bullet_list: "Lista punktowana",
    task_list: "Lista zadań",
    quote: "Cytat",
};

const PT: FormatText = FormatText {
    heading: "Título",
    heading_n: "Título {}",
    paragraph: "Texto normal",
    bold: "Negrito",
    italic: "Itálico",
    strikethrough: "Rasurado",
    code: "Código",
    link: "Ligação",
    code_block: "Bloco de código",
    ordered_list: "Lista numerada",
    bullet_list: "Lista com marcas",
    task_list: "Lista de tarefas",
    quote: "Citação",
};

const RO: FormatText = FormatText {
    heading: "Titlu",
    heading_n: "Titlu {}",
    paragraph: "Text normal",
    bold: "Aldin",
    italic: "Cursiv",
    strikethrough: "Tăiat",
    code: "Cod",
    link: "Link",
    code_block: "Bloc de cod",
    ordered_list: "Listă numerotată",
    bullet_list: "Listă cu marcatori",
    task_list: "Listă de sarcini",
    quote: "Citat",
};

const SK: FormatText = FormatText {
    heading: "Nadpis",
    heading_n: "Nadpis {}",
    paragraph: "Bežný text",
    bold: "Tučné",
    italic: "Kurzíva",
    strikethrough: "Prečiarknuté",
    code: "Kód",
    link: "Odkaz",
    code_block: "Blok kódu",
    ordered_list: "Číslovaný zoznam",
    bullet_list: "Zoznam s odrážkami",
    task_list: "Zoznam úloh",
    quote: "Citát",
};

const SL: FormatText = FormatText {
    heading: "Naslov",
    heading_n: "Naslov {}",
    paragraph: "Navadno besedilo",
    bold: "Krepko",
    italic: "Ležeče",
    strikethrough: "Prečrtano",
    code: "Koda",
    link: "Povezava",
    code_block: "Blok kode",
    ordered_list: "Oštevilčen seznam",
    bullet_list: "Seznam z oznakami",
    task_list: "Seznam opravil",
    quote: "Citat",
};

const SV: FormatText = FormatText {
    heading: "Rubrik",
    heading_n: "Rubrik {}",
    paragraph: "Normal text",
    bold: "Fetstil",
    italic: "Kursiv",
    strikethrough: "Genomstruken",
    code: "Kod",
    link: "Länk",
    code_block: "Kodblock",
    ordered_list: "Numrerad lista",
    bullet_list: "Punktlista",
    task_list: "Uppgiftslista",
    quote: "Citat",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_names_every_level() {
        for lang in Lang::ALL {
            let text = of(lang);
            assert!(text.heading_n.contains("{}"), "{lang:?}");
            assert!(!text.bold.is_empty(), "{lang:?}");
        }
    }
}
