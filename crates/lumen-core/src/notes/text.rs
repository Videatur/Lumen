//! Text and trigger keywords of the notes, in every language.
//!
//! Kept next to the feature (like the flight panel) so that a missing
//! language is a compile error in one place. Keywords are lower case.

use crate::i18n::{self, CommandText, Lang};

/// The notes' text in one language.
#[derive(Debug)]
pub struct NotesText {
    /// Section of the note results, and the settings group.
    pub section: &'static str,
    /// "Crea una nota"; "crea un…" must find it, like "Crea uno snippet".
    pub create: CommandText,
    pub create_subtitle: &'static str,
    /// Opens the notes window on the last note.
    pub open: CommandText,
    pub open_subtitle: &'static str,
    /// Title of a note with no text yet.
    pub untitled: &'static str,
    /// Shown in an empty note.
    pub placeholder: &'static str,
    /// Placeholder of the search field of the note list.
    pub search_placeholder: &'static str,
    /// Header of the deleted notes in the list.
    pub recently_deleted: &'static str,
    pub editor_footer: &'static str,
    pub browser_footer: &'static str,
    /// Keys of the note list in the launcher (navigation first, Esc last).
    pub list_footer: &'static str,
    /// "Title", in the information under a note.
    pub title_label: &'static str,
    /// The list has no notes.
    pub empty: &'static str,
    /// "{} parola", "{} parole".
    pub words_one: &'static str,
    pub words_other: &'static str,
    /// Settings: the global shortcut of the notes window.
    pub hotkey: &'static str,
    /// Settings: the window floats above the others.
    pub always_on_top: &'static str,
    /// Settings: the shortcut starts the new note with the text selected
    /// in the program in front.
    pub selected_text: &'static str,
}

/// The text of the active language.
pub fn text() -> &'static NotesText {
    of(i18n::lang())
}

/// The keywords to try: the active language, then English.
pub fn keyword_texts() -> impl Iterator<Item = &'static NotesText> {
    let active = i18n::lang();
    std::iter::once(of(active)).chain((active != Lang::En).then(|| of(Lang::En)))
}

/// The notes' text in `lang`.
pub fn of(lang: Lang) -> &'static NotesText {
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

const BG: NotesText = NotesText {
    section: "Бележки",
    create: CommandText {
        title: "Създай бележка",
        keywords: &["нова бележка", "създай бележка"],
    },
    create_subtitle: "Напиши бележка в Markdown в плаващ прозорец",
    open: CommandText {
        title: "Отвори бележките",
        keywords: &["търси бележки"],
    },
    open_subtitle: "Покажи бележките си",
    untitled: "Бележка без заглавие",
    placeholder: "Пиши нещо… (поддържа Markdown)",
    search_placeholder: "Търси в бележките",
    recently_deleted: "Скоро изтрити",
    editor_footer: "Ctrl+N Нова · Ctrl+P Бележки · Esc Затвори",
    browser_footer: "↵ Отвори · Ctrl+Shift+Del Изтрий · Esc Назад",
    list_footer: "↑↓ Навигация · ↵ Отвори · Ctrl+↵ Копиране · Ctrl+N Нова · Ctrl+Shift+Del Изтриване · Esc Назад",
    title_label: "Заглавие",
    empty: "Няма бележки",
    words_one: "{} дума",
    words_other: "{} думи",
    hotkey: "Клавишна комбинация за бележките",
    always_on_top: "Винаги отгоре",
    selected_text: "Нова бележка с избрания текст",
};

const CS: NotesText = NotesText {
    section: "Poznámky",
    create: CommandText {
        title: "Vytvořit poznámku",
        keywords: &["nová poznámka", "vytvořit poznámku"],
    },
    create_subtitle: "Napište poznámku v Markdownu v plovoucím okně",
    open: CommandText {
        title: "Otevřít poznámky",
        keywords: &["hledat poznámky"],
    },
    open_subtitle: "Zobrazí vaše poznámky",
    untitled: "Poznámka bez názvu",
    placeholder: "Napište něco… (podporuje Markdown)",
    search_placeholder: "Hledat v poznámkách",
    recently_deleted: "Nedávno smazané",
    editor_footer: "Ctrl+N Nová · Ctrl+P Poznámky · Esc Zavřít",
    browser_footer: "↵ Otevřít · Ctrl+Shift+Del Smazat · Esc Zpět",
    list_footer: "↑↓ Procházet · ↵ Otevřít · Ctrl+↵ Kopírovat · Ctrl+N Nová · Ctrl+Shift+Del Smazat · Esc Zpět",
    title_label: "Název",
    empty: "Žádné poznámky",
    words_one: "{} slovo",
    words_other: "{} slov",
    hotkey: "Zkratka poznámek",
    always_on_top: "Vždy navrchu",
    selected_text: "Nová poznámka s vybraným textem",
};

const DA: NotesText = NotesText {
    section: "Noter",
    create: CommandText {
        title: "Opret en note",
        keywords: &["ny note", "opret note"],
    },
    create_subtitle: "Skriv en note i Markdown i et svævende vindue",
    open: CommandText {
        title: "Åbn noter",
        keywords: &["søg i noter"],
    },
    open_subtitle: "Vis dine noter",
    untitled: "Note uden titel",
    placeholder: "Skriv noget… (Markdown understøttes)",
    search_placeholder: "Søg i noter",
    recently_deleted: "Slettet for nylig",
    editor_footer: "Ctrl+N Ny · Ctrl+P Noter · Esc Luk",
    browser_footer: "↵ Åbn · Ctrl+Shift+Del Slet · Esc Tilbage",
    list_footer: "↑↓ Naviger · ↵ Åbn · Ctrl+↵ Kopiér · Ctrl+N Ny · Ctrl+Shift+Del Slet · Esc Tilbage",
    title_label: "Titel",
    empty: "Ingen noter",
    words_one: "{} ord",
    words_other: "{} ord",
    hotkey: "Genvej til noter",
    always_on_top: "Altid øverst",
    selected_text: "Ny note med den markerede tekst",
};

const DE: NotesText = NotesText {
    section: "Notizen",
    create: CommandText {
        title: "Notiz erstellen",
        keywords: &["neue notiz", "notiz erstellen"],
    },
    create_subtitle: "Eine Notiz in Markdown in einem schwebenden Fenster schreiben",
    open: CommandText {
        title: "Notizen öffnen",
        keywords: &["notizen durchsuchen"],
    },
    open_subtitle: "Zeigt deine Notizen",
    untitled: "Notiz ohne Titel",
    placeholder: "Schreib etwas… (Markdown wird unterstützt)",
    search_placeholder: "Notizen durchsuchen",
    recently_deleted: "Zuletzt gelöscht",
    editor_footer: "Strg+N Neu · Strg+P Notizen · Esc Schließen",
    browser_footer: "↵ Öffnen · Strg+Umschalt+Entf Löschen · Esc Zurück",
    list_footer: "↑↓ Navigieren · ↵ Öffnen · Strg+↵ Kopieren · Strg+N Neu · Strg+Umschalt+Entf Löschen · Esc Zurück",
    title_label: "Titel",
    empty: "Keine Notizen",
    words_one: "{} Wort",
    words_other: "{} Wörter",
    hotkey: "Tastenkürzel für Notizen",
    always_on_top: "Immer im Vordergrund",
    selected_text: "Neue Notiz mit markiertem Text",
};

const EL: NotesText = NotesText {
    section: "Σημειώσεις",
    create: CommandText {
        title: "Δημιουργία σημείωσης",
        keywords: &["νέα σημείωση", "δημιουργία σημείωσης"],
    },
    create_subtitle: "Γράψτε μια σημείωση σε Markdown σε αιωρούμενο παράθυρο",
    open: CommandText {
        title: "Άνοιγμα σημειώσεων",
        keywords: &["αναζήτηση σημειώσεων"],
    },
    open_subtitle: "Εμφανίζει τις σημειώσεις σας",
    untitled: "Σημείωση χωρίς τίτλο",
    placeholder: "Γράψτε κάτι… (υποστηρίζεται Markdown)",
    search_placeholder: "Αναζήτηση στις σημειώσεις",
    recently_deleted: "Διαγράφηκαν πρόσφατα",
    editor_footer: "Ctrl+N Νέα · Ctrl+P Σημειώσεις · Esc Κλείσιμο",
    browser_footer: "↵ Άνοιγμα · Ctrl+Shift+Del Διαγραφή · Esc Πίσω",
    list_footer: "↑↓ Πλοήγηση · ↵ Άνοιγμα · Ctrl+↵ Αντιγραφή · Ctrl+N Νέα · Ctrl+Shift+Del Διαγραφή · Esc Πίσω",
    title_label: "Τίτλος",
    empty: "Δεν υπάρχουν σημειώσεις",
    words_one: "{} λέξη",
    words_other: "{} λέξεις",
    hotkey: "Συντόμευση σημειώσεων",
    always_on_top: "Πάντα στην κορυφή",
    selected_text: "Νέα σημείωση με το επιλεγμένο κείμενο",
};

const EN: NotesText = NotesText {
    section: "Notes",
    create: CommandText {
        title: "Create a note",
        keywords: &["new note", "create note", "write note"],
    },
    create_subtitle: "Write a Markdown note in a floating window",
    open: CommandText {
        title: "Open notes",
        keywords: &["search notes", "browse notes"],
    },
    open_subtitle: "Show your notes",
    untitled: "Untitled note",
    placeholder: "Write something… (Markdown supported)",
    search_placeholder: "Search notes",
    recently_deleted: "Recently deleted",
    editor_footer: "Ctrl+N New · Ctrl+P Notes · Esc Close",
    browser_footer: "↵ Open · Ctrl+Shift+Del Delete · Esc Back",
    list_footer: "↑↓ Navigate · ↵ Open · Ctrl+↵ Copy · Ctrl+N New · Ctrl+Shift+Del Delete · Esc Back",
    title_label: "Title",
    empty: "No notes",
    words_one: "{} word",
    words_other: "{} words",
    hotkey: "Notes shortcut",
    always_on_top: "Always on top",
    selected_text: "New note from selected text",
};

const ES: NotesText = NotesText {
    section: "Notas",
    create: CommandText {
        title: "Crear una nota",
        keywords: &["nueva nota", "crear nota"],
    },
    create_subtitle: "Escribe una nota en Markdown en una ventana flotante",
    open: CommandText {
        title: "Abrir notas",
        keywords: &["buscar notas"],
    },
    open_subtitle: "Muestra tus notas",
    untitled: "Nota sin título",
    placeholder: "Escribe algo… (admite Markdown)",
    search_placeholder: "Buscar en las notas",
    recently_deleted: "Eliminadas recientemente",
    editor_footer: "Ctrl+N Nueva · Ctrl+P Notas · Esc Cerrar",
    browser_footer: "↵ Abrir · Ctrl+Shift+Supr Eliminar · Esc Atrás",
    list_footer: "↑↓ Navegar · ↵ Abrir · Ctrl+↵ Copiar · Ctrl+N Nueva · Ctrl+Shift+Supr Eliminar · Esc Volver",
    title_label: "Título",
    empty: "No hay notas",
    words_one: "{} palabra",
    words_other: "{} palabras",
    hotkey: "Atajo de las notas",
    always_on_top: "Siempre visible",
    selected_text: "Nueva nota con el texto seleccionado",
};

const ET: NotesText = NotesText {
    section: "Märkmed",
    create: CommandText {
        title: "Loo märge",
        keywords: &["uus märge", "loo märge"],
    },
    create_subtitle: "Kirjuta Markdowni märge hõljuvas aknas",
    open: CommandText {
        title: "Ava märkmed",
        keywords: &["otsi märkmeid"],
    },
    open_subtitle: "Näita sinu märkmeid",
    untitled: "Pealkirjata märge",
    placeholder: "Kirjuta midagi… (Markdown on toetatud)",
    search_placeholder: "Otsi märkmetest",
    recently_deleted: "Hiljuti kustutatud",
    editor_footer: "Ctrl+N Uus · Ctrl+P Märkmed · Esc Sulge",
    browser_footer: "↵ Ava · Ctrl+Shift+Del Kustuta · Esc Tagasi",
    list_footer: "↑↓ Liigu · ↵ Ava · Ctrl+↵ Kopeeri · Ctrl+N Uus · Ctrl+Shift+Del Kustuta · Esc Tagasi",
    title_label: "Pealkiri",
    empty: "Märkmeid pole",
    words_one: "{} sõna",
    words_other: "{} sõna",
    hotkey: "Märkmete otsetee",
    always_on_top: "Alati pealmine",
    selected_text: "Uus märge valitud tekstiga",
};

const FI: NotesText = NotesText {
    section: "Muistiinpanot",
    create: CommandText {
        title: "Luo muistiinpano",
        keywords: &["uusi muistiinpano", "luo muistiinpano"],
    },
    create_subtitle: "Kirjoita Markdown-muistiinpano kelluvaan ikkunaan",
    open: CommandText {
        title: "Avaa muistiinpanot",
        keywords: &["hae muistiinpanoista"],
    },
    open_subtitle: "Näyttää muistiinpanosi",
    untitled: "Nimetön muistiinpano",
    placeholder: "Kirjoita jotain… (Markdown tuettu)",
    search_placeholder: "Hae muistiinpanoista",
    recently_deleted: "Äskettäin poistetut",
    editor_footer: "Ctrl+N Uusi · Ctrl+P Muistiinpanot · Esc Sulje",
    browser_footer: "↵ Avaa · Ctrl+Shift+Del Poista · Esc Takaisin",
    list_footer: "↑↓ Liiku · ↵ Avaa · Ctrl+↵ Kopioi · Ctrl+N Uusi · Ctrl+Shift+Del Poista · Esc Takaisin",
    title_label: "Otsikko",
    empty: "Ei muistiinpanoja",
    words_one: "{} sana",
    words_other: "{} sanaa",
    hotkey: "Muistiinpanojen pikanäppäin",
    always_on_top: "Aina päällimmäisenä",
    selected_text: "Uusi muistiinpano valitusta tekstistä",
};

const FR: NotesText = NotesText {
    section: "Notes",
    create: CommandText {
        title: "Créer une note",
        keywords: &["nouvelle note", "créer une note"],
    },
    create_subtitle: "Écrire une note en Markdown dans une fenêtre flottante",
    open: CommandText {
        title: "Ouvrir les notes",
        keywords: &["rechercher des notes"],
    },
    open_subtitle: "Affiche vos notes",
    untitled: "Note sans titre",
    placeholder: "Écrivez quelque chose… (Markdown pris en charge)",
    search_placeholder: "Rechercher dans les notes",
    recently_deleted: "Supprimées récemment",
    editor_footer: "Ctrl+N Nouvelle · Ctrl+P Notes · Échap Fermer",
    browser_footer: "↵ Ouvrir · Ctrl+Shift+Suppr Supprimer · Échap Retour",
    list_footer: "↑↓ Naviguer · ↵ Ouvrir · Ctrl+↵ Copier · Ctrl+N Nouvelle · Ctrl+Shift+Suppr Supprimer · Échap Retour",
    title_label: "Titre",
    empty: "Aucune note",
    words_one: "{} mot",
    words_other: "{} mots",
    hotkey: "Raccourci des notes",
    always_on_top: "Toujours au premier plan",
    selected_text: "Nouvelle note avec le texte sélectionné",
};

const GA: NotesText = NotesText {
    section: "Nótaí",
    create: CommandText {
        title: "Cruthaigh nóta",
        keywords: &["nóta nua", "cruthaigh nóta"],
    },
    create_subtitle: "Scríobh nóta Markdown i bhfuinneog ar snámh",
    open: CommandText {
        title: "Oscail na nótaí",
        keywords: &["cuardaigh nótaí"],
    },
    open_subtitle: "Taispeáin do chuid nótaí",
    untitled: "Nóta gan teideal",
    placeholder: "Scríobh rud éigin… (tacaítear le Markdown)",
    search_placeholder: "Cuardaigh sna nótaí",
    recently_deleted: "Scriosta le déanaí",
    editor_footer: "Ctrl+N Nua · Ctrl+P Nótaí · Esc Dún",
    browser_footer: "↵ Oscail · Ctrl+Shift+Del Scrios · Esc Siar",
    list_footer: "↑↓ Nascleanúint · ↵ Oscail · Ctrl+↵ Cóipeáil · Ctrl+N Nua · Ctrl+Shift+Del Scrios · Esc Siar",
    title_label: "Teideal",
    empty: "Níl aon nótaí",
    words_one: "{} focal",
    words_other: "{} focal",
    hotkey: "Aicearra na nótaí",
    always_on_top: "I gcónaí ar barr",
    selected_text: "Nóta nua ón téacs roghnaithe",
};

const HR: NotesText = NotesText {
    section: "Bilješke",
    create: CommandText {
        title: "Stvori bilješku",
        keywords: &["nova bilješka", "stvori bilješku"],
    },
    create_subtitle: "Napiši bilješku u Markdownu u plutajućem prozoru",
    open: CommandText {
        title: "Otvori bilješke",
        keywords: &["pretraži bilješke"],
    },
    open_subtitle: "Prikazuje tvoje bilješke",
    untitled: "Bilješka bez naslova",
    placeholder: "Napiši nešto… (podržan Markdown)",
    search_placeholder: "Pretraži bilješke",
    recently_deleted: "Nedavno izbrisane",
    editor_footer: "Ctrl+N Nova · Ctrl+P Bilješke · Esc Zatvori",
    browser_footer: "↵ Otvori · Ctrl+Shift+Del Izbriši · Esc Natrag",
    list_footer: "↑↓ Kretanje · ↵ Otvori · Ctrl+↵ Kopiraj · Ctrl+N Nova · Ctrl+Shift+Del Izbriši · Esc Natrag",
    title_label: "Naslov",
    empty: "Nema bilješki",
    words_one: "{} riječ",
    words_other: "{} riječi",
    hotkey: "Prečac za bilješke",
    always_on_top: "Uvijek na vrhu",
    selected_text: "Nova bilješka s odabranim tekstom",
};

const HU: NotesText = NotesText {
    section: "Jegyzetek",
    create: CommandText {
        title: "Jegyzet létrehozása",
        keywords: &["új jegyzet", "jegyzet létrehozása"],
    },
    create_subtitle: "Markdown-jegyzet írása lebegő ablakban",
    open: CommandText {
        title: "Jegyzetek megnyitása",
        keywords: &["jegyzetek keresése"],
    },
    open_subtitle: "Megjeleníti a jegyzeteidet",
    untitled: "Névtelen jegyzet",
    placeholder: "Írj valamit… (Markdown támogatott)",
    search_placeholder: "Keresés a jegyzetekben",
    recently_deleted: "Nemrég törölt",
    editor_footer: "Ctrl+N Új · Ctrl+P Jegyzetek · Esc Bezárás",
    browser_footer: "↵ Megnyitás · Ctrl+Shift+Del Törlés · Esc Vissza",
    list_footer: "↑↓ Navigálás · ↵ Megnyitás · Ctrl+↵ Másolás · Ctrl+N Új · Ctrl+Shift+Del Törlés · Esc Vissza",
    title_label: "Cím",
    empty: "Nincsenek jegyzetek",
    words_one: "{} szó",
    words_other: "{} szó",
    hotkey: "Jegyzetek billentyűparancsa",
    always_on_top: "Mindig felül",
    selected_text: "Új jegyzet a kijelölt szövegből",
};

const IT: NotesText = NotesText {
    section: "Note",
    create: CommandText {
        title: "Crea una nota",
        keywords: &["nuova nota", "crea nota", "scrivi nota"],
    },
    create_subtitle: "Scrivi una nota in Markdown in una finestra fluttuante",
    open: CommandText {
        title: "Apri le note",
        keywords: &["cerca note", "sfoglia note"],
    },
    open_subtitle: "Mostra le tue note",
    untitled: "Nota senza titolo",
    placeholder: "Scrivi qualcosa… (Markdown supportato)",
    search_placeholder: "Cerca nelle note",
    recently_deleted: "Eliminate di recente",
    editor_footer: "Ctrl+N Nuova · Ctrl+P Note · Esc Chiudi",
    browser_footer: "↵ Apri · Ctrl+Shift+Canc Elimina · Esc Indietro",
    list_footer: "↑↓ Naviga · ↵ Apri · Ctrl+↵ Copia · Ctrl+N Nuova · Ctrl+Shift+Canc Elimina · Esc Indietro",
    title_label: "Titolo",
    empty: "Nessuna nota",
    words_one: "{} parola",
    words_other: "{} parole",
    hotkey: "Scorciatoia delle note",
    always_on_top: "Sempre in primo piano",
    selected_text: "Nuova nota dal testo selezionato",
};

const LT: NotesText = NotesText {
    section: "Užrašai",
    create: CommandText {
        title: "Sukurti užrašą",
        keywords: &["naujas užrašas", "sukurti užrašą"],
    },
    create_subtitle: "Rašykite Markdown užrašą slankiajame lange",
    open: CommandText {
        title: "Atidaryti užrašus",
        keywords: &["ieškoti užrašų"],
    },
    open_subtitle: "Rodo jūsų užrašus",
    untitled: "Užrašas be pavadinimo",
    placeholder: "Parašykite ką nors… (palaikomas Markdown)",
    search_placeholder: "Ieškoti užrašuose",
    recently_deleted: "Neseniai ištrinti",
    editor_footer: "Ctrl+N Naujas · Ctrl+P Užrašai · Esc Uždaryti",
    browser_footer: "↵ Atidaryti · Ctrl+Shift+Del Ištrinti · Esc Atgal",
    list_footer: "↑↓ Naršyti · ↵ Atidaryti · Ctrl+↵ Kopijuoti · Ctrl+N Naujas · Ctrl+Shift+Del Ištrinti · Esc Atgal",
    title_label: "Pavadinimas",
    empty: "Užrašų nėra",
    words_one: "{} žodis",
    words_other: "{} žodžiai",
    hotkey: "Užrašų spartusis klavišas",
    always_on_top: "Visada viršuje",
    selected_text: "Naujas užrašas iš pažymėto teksto",
};

const LV: NotesText = NotesText {
    section: "Piezīmes",
    create: CommandText {
        title: "Izveidot piezīmi",
        keywords: &["jauna piezīme", "izveidot piezīmi"],
    },
    create_subtitle: "Raksti Markdown piezīmi peldošā logā",
    open: CommandText {
        title: "Atvērt piezīmes",
        keywords: &["meklēt piezīmes"],
    },
    open_subtitle: "Parāda tavas piezīmes",
    untitled: "Piezīme bez nosaukuma",
    placeholder: "Uzraksti kaut ko… (atbalsta Markdown)",
    search_placeholder: "Meklēt piezīmēs",
    recently_deleted: "Nesen dzēstās",
    editor_footer: "Ctrl+N Jauna · Ctrl+P Piezīmes · Esc Aizvērt",
    browser_footer: "↵ Atvērt · Ctrl+Shift+Del Dzēst · Esc Atpakaļ",
    list_footer: "↑↓ Pārvietoties · ↵ Atvērt · Ctrl+↵ Kopēt · Ctrl+N Jauna · Ctrl+Shift+Del Dzēst · Esc Atpakaļ",
    title_label: "Nosaukums",
    empty: "Nav piezīmju",
    words_one: "{} vārds",
    words_other: "{} vārdi",
    hotkey: "Piezīmju īsinājumtaustiņš",
    always_on_top: "Vienmēr virspusē",
    selected_text: "Jauna piezīme no atlasītā teksta",
};

const MT: NotesText = NotesText {
    section: "Noti",
    create: CommandText {
        title: "Oħloq nota",
        keywords: &["nota ġdida", "oħloq nota"],
    },
    create_subtitle: "Ikteb nota bil-Markdown f'tieqa li tvarja",
    open: CommandText {
        title: "Iftaħ in-noti",
        keywords: &["fittex noti"],
    },
    open_subtitle: "Uri n-noti tiegħek",
    untitled: "Nota mingħajr titlu",
    placeholder: "Ikteb xi ħaġa… (Markdown appoġġjat)",
    search_placeholder: "Fittex fin-noti",
    recently_deleted: "Imħassra reċentement",
    editor_footer: "Ctrl+N Ġdida · Ctrl+P Noti · Esc Agħlaq",
    browser_footer: "↵ Iftaħ · Ctrl+Shift+Del Ħassar · Esc Lura",
    list_footer: "↑↓ Innaviga · ↵ Iftaħ · Ctrl+↵ Ikkopja · Ctrl+N Ġdida · Ctrl+Shift+Del Ħassar · Esc Lura",
    title_label: "Titlu",
    empty: "L-ebda nota",
    words_one: "{} kelma",
    words_other: "{} kliem",
    hotkey: "Shortcut tan-noti",
    always_on_top: "Dejjem fuq",
    selected_text: "Nota ġdida mit-test magħżul",
};

const NL: NotesText = NotesText {
    section: "Notities",
    create: CommandText {
        title: "Notitie maken",
        keywords: &["nieuwe notitie", "notitie maken"],
    },
    create_subtitle: "Schrijf een Markdown-notitie in een zwevend venster",
    open: CommandText {
        title: "Notities openen",
        keywords: &["notities zoeken"],
    },
    open_subtitle: "Toont je notities",
    untitled: "Notitie zonder titel",
    placeholder: "Schrijf iets… (Markdown wordt ondersteund)",
    search_placeholder: "Zoeken in notities",
    recently_deleted: "Onlangs verwijderd",
    editor_footer: "Ctrl+N Nieuw · Ctrl+P Notities · Esc Sluiten",
    browser_footer: "↵ Openen · Ctrl+Shift+Del Verwijderen · Esc Terug",
    list_footer: "↑↓ Navigeren · ↵ Openen · Ctrl+↵ Kopiëren · Ctrl+N Nieuw · Ctrl+Shift+Del Verwijderen · Esc Terug",
    title_label: "Titel",
    empty: "Geen notities",
    words_one: "{} woord",
    words_other: "{} woorden",
    hotkey: "Sneltoets voor notities",
    always_on_top: "Altijd bovenaan",
    selected_text: "Nieuwe notitie met geselecteerde tekst",
};

const PL: NotesText = NotesText {
    section: "Notatki",
    create: CommandText {
        title: "Utwórz notatkę",
        keywords: &["nowa notatka", "utwórz notatkę"],
    },
    create_subtitle: "Napisz notatkę w Markdownie w pływającym oknie",
    open: CommandText {
        title: "Otwórz notatki",
        keywords: &["szukaj notatek"],
    },
    open_subtitle: "Pokazuje twoje notatki",
    untitled: "Notatka bez tytułu",
    placeholder: "Napisz coś… (obsługuje Markdown)",
    search_placeholder: "Szukaj w notatkach",
    recently_deleted: "Ostatnio usunięte",
    editor_footer: "Ctrl+N Nowa · Ctrl+P Notatki · Esc Zamknij",
    browser_footer: "↵ Otwórz · Ctrl+Shift+Del Usuń · Esc Wstecz",
    list_footer: "↑↓ Nawigacja · ↵ Otwórz · Ctrl+↵ Kopiuj · Ctrl+N Nowa · Ctrl+Shift+Del Usuń · Esc Wstecz",
    title_label: "Tytuł",
    empty: "Brak notatek",
    words_one: "{} słowo",
    words_other: "{} słów",
    hotkey: "Skrót notatek",
    always_on_top: "Zawsze na wierzchu",
    selected_text: "Nowa notatka z zaznaczonego tekstu",
};

const PT: NotesText = NotesText {
    section: "Notas",
    create: CommandText {
        title: "Criar uma nota",
        keywords: &["nova nota", "criar nota"],
    },
    create_subtitle: "Escreva uma nota em Markdown numa janela flutuante",
    open: CommandText {
        title: "Abrir notas",
        keywords: &["pesquisar notas"],
    },
    open_subtitle: "Mostra as suas notas",
    untitled: "Nota sem título",
    placeholder: "Escreva algo… (Markdown suportado)",
    search_placeholder: "Pesquisar nas notas",
    recently_deleted: "Eliminadas recentemente",
    editor_footer: "Ctrl+N Nova · Ctrl+P Notas · Esc Fechar",
    browser_footer: "↵ Abrir · Ctrl+Shift+Del Eliminar · Esc Voltar",
    list_footer: "↑↓ Navegar · ↵ Abrir · Ctrl+↵ Copiar · Ctrl+N Nova · Ctrl+Shift+Del Eliminar · Esc Voltar",
    title_label: "Título",
    empty: "Sem notas",
    words_one: "{} palavra",
    words_other: "{} palavras",
    hotkey: "Atalho das notas",
    always_on_top: "Sempre visível",
    selected_text: "Nova nota com o texto selecionado",
};

const RO: NotesText = NotesText {
    section: "Note",
    create: CommandText {
        title: "Creează o notă",
        keywords: &["notă nouă", "creează notă"],
    },
    create_subtitle: "Scrie o notă în Markdown într-o fereastră plutitoare",
    open: CommandText {
        title: "Deschide notele",
        keywords: &["caută note"],
    },
    open_subtitle: "Afișează notele tale",
    untitled: "Notă fără titlu",
    placeholder: "Scrie ceva… (Markdown acceptat)",
    search_placeholder: "Caută în note",
    recently_deleted: "Șterse recent",
    editor_footer: "Ctrl+N Nouă · Ctrl+P Note · Esc Închide",
    browser_footer: "↵ Deschide · Ctrl+Shift+Del Șterge · Esc Înapoi",
    list_footer: "↑↓ Navigare · ↵ Deschide · Ctrl+↵ Copiază · Ctrl+N Nouă · Ctrl+Shift+Del Șterge · Esc Înapoi",
    title_label: "Titlu",
    empty: "Nicio notă",
    words_one: "{} cuvânt",
    words_other: "{} cuvinte",
    hotkey: "Comanda rapidă a notelor",
    always_on_top: "Mereu deasupra",
    selected_text: "Notă nouă din textul selectat",
};

const SK: NotesText = NotesText {
    section: "Poznámky",
    create: CommandText {
        title: "Vytvoriť poznámku",
        keywords: &["nová poznámka", "vytvoriť poznámku"],
    },
    create_subtitle: "Napíšte poznámku v Markdowne v plávajúcom okne",
    open: CommandText {
        title: "Otvoriť poznámky",
        keywords: &["hľadať poznámky"],
    },
    open_subtitle: "Zobrazí vaše poznámky",
    untitled: "Poznámka bez názvu",
    placeholder: "Napíšte niečo… (podporuje Markdown)",
    search_placeholder: "Hľadať v poznámkach",
    recently_deleted: "Nedávno odstránené",
    editor_footer: "Ctrl+N Nová · Ctrl+P Poznámky · Esc Zavrieť",
    browser_footer: "↵ Otvoriť · Ctrl+Shift+Del Odstrániť · Esc Späť",
    list_footer: "↑↓ Prechádzať · ↵ Otvoriť · Ctrl+↵ Kopírovať · Ctrl+N Nová · Ctrl+Shift+Del Odstrániť · Esc Späť",
    title_label: "Názov",
    empty: "Žiadne poznámky",
    words_one: "{} slovo",
    words_other: "{} slov",
    hotkey: "Skratka poznámok",
    always_on_top: "Vždy navrchu",
    selected_text: "Nová poznámka s označeným textom",
};

const SL: NotesText = NotesText {
    section: "Zapiski",
    create: CommandText {
        title: "Ustvari zapisek",
        keywords: &["nov zapisek", "ustvari zapisek"],
    },
    create_subtitle: "Napiši zapisek v Markdownu v plavajočem oknu",
    open: CommandText {
        title: "Odpri zapiske",
        keywords: &["išči zapiske"],
    },
    open_subtitle: "Prikaže tvoje zapiske",
    untitled: "Zapisek brez naslova",
    placeholder: "Napiši nekaj… (podpira Markdown)",
    search_placeholder: "Išči po zapiskih",
    recently_deleted: "Nedavno izbrisani",
    editor_footer: "Ctrl+N Nov · Ctrl+P Zapiski · Esc Zapri",
    browser_footer: "↵ Odpri · Ctrl+Shift+Del Izbriši · Esc Nazaj",
    list_footer: "↑↓ Premikanje · ↵ Odpri · Ctrl+↵ Kopiraj · Ctrl+N Nov · Ctrl+Shift+Del Izbriši · Esc Nazaj",
    title_label: "Naslov",
    empty: "Ni zapiskov",
    words_one: "{} beseda",
    words_other: "{} besed",
    hotkey: "Bližnjica za zapiske",
    always_on_top: "Vedno na vrhu",
    selected_text: "Nova opomba iz izbranega besedila",
};

const SV: NotesText = NotesText {
    section: "Anteckningar",
    create: CommandText {
        title: "Skapa en anteckning",
        keywords: &["ny anteckning", "skapa anteckning"],
    },
    create_subtitle: "Skriv en anteckning i Markdown i ett flytande fönster",
    open: CommandText {
        title: "Öppna anteckningar",
        keywords: &["sök anteckningar"],
    },
    open_subtitle: "Visar dina anteckningar",
    untitled: "Anteckning utan titel",
    placeholder: "Skriv något… (Markdown stöds)",
    search_placeholder: "Sök i anteckningar",
    recently_deleted: "Nyligen raderade",
    editor_footer: "Ctrl+N Ny · Ctrl+P Anteckningar · Esc Stäng",
    browser_footer: "↵ Öppna · Ctrl+Shift+Del Radera · Esc Tillbaka",
    list_footer: "↑↓ Navigera · ↵ Öppna · Ctrl+↵ Kopiera · Ctrl+N Ny · Ctrl+Shift+Del Radera · Esc Tillbaka",
    title_label: "Titel",
    empty: "Inga anteckningar",
    words_one: "{} ord",
    words_other: "{} ord",
    hotkey: "Kortkommando för anteckningar",
    always_on_top: "Alltid överst",
    selected_text: "Ny anteckning med markerad text",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_complete() {
        for lang in Lang::ALL {
            let t = of(lang);
            for s in [
                t.section,
                t.create.title,
                t.create_subtitle,
                t.open.title,
                t.open_subtitle,
                t.untitled,
                t.placeholder,
                t.search_placeholder,
                t.recently_deleted,
                t.editor_footer,
                t.browser_footer,
                t.empty,
                t.hotkey,
                t.always_on_top,
                t.selected_text,
            ] {
                assert!(!s.is_empty(), "{lang:?}");
            }
            assert_eq!(t.words_one.matches("{}").count(), 1, "{lang:?}");
            assert_eq!(t.words_other.matches("{}").count(), 1, "{lang:?}");
            for k in t.create.keywords.iter().chain(t.open.keywords) {
                assert_eq!(*k, k.to_lowercase(), "{lang:?}");
            }
        }
    }
}
