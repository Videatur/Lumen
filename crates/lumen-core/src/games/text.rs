//! Text and keywords of the games results, in every language.
//!
//! Kept next to the feature (like the stocks) so that a missing language
//! is a compile error in one place. Keywords are lower case.

use crate::i18n::{self, Lang};

/// The games results' text in one language.
#[derive(Debug)]
pub struct GamesText {
    /// Section of the results ("Giochi").
    pub section: &'static str,
    /// What typing a keyword alone does: list every game.
    pub list_all: &'static str,
    /// Typed alone, list every installed game (`giochi`).
    pub keywords: &'static [&'static str],
}

/// The text of the active language.
pub fn text() -> &'static GamesText {
    of(i18n::lang())
}

/// The keywords understood: the active language's, then English.
pub fn keyword_texts() -> impl Iterator<Item = &'static GamesText> {
    let active = i18n::lang();
    std::iter::once(of(active)).chain((active != Lang::En).then(|| of(Lang::En)))
}

/// The games results' text in `lang`.
pub fn of(lang: Lang) -> &'static GamesText {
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

const BG: GamesText = GamesText {
    section: "Игри",
    list_all: "Всички игри",
    keywords: &["игри", "игра"],
};

const CS: GamesText = GamesText {
    section: "Hry",
    list_all: "Všechny hry",
    keywords: &["hry", "hra"],
};

const DA: GamesText = GamesText {
    section: "Spil",
    list_all: "Alle spil",
    keywords: &["spil"],
};

const DE: GamesText = GamesText {
    section: "Spiele",
    list_all: "Alle Spiele",
    keywords: &["spiele", "spiel"],
};

const EL: GamesText = GamesText {
    section: "Παιχνίδια",
    list_all: "Όλα τα παιχνίδια",
    keywords: &["παιχνίδια", "παιχνίδι", "παιχνιδια", "παιχνιδι"],
};

const EN: GamesText = GamesText {
    section: "Games",
    list_all: "All games",
    keywords: &["games", "game"],
};

const ES: GamesText = GamesText {
    section: "Juegos",
    list_all: "Todos los juegos",
    keywords: &["juegos", "juego"],
};

const ET: GamesText = GamesText {
    section: "Mängud",
    list_all: "Kõik mängud",
    keywords: &["mängud", "mäng"],
};

const FI: GamesText = GamesText {
    section: "Pelit",
    list_all: "Kaikki pelit",
    keywords: &["pelit", "peli"],
};

const FR: GamesText = GamesText {
    section: "Jeux",
    list_all: "Tous les jeux",
    keywords: &["jeux", "jeu"],
};

const GA: GamesText = GamesText {
    section: "Cluichí",
    list_all: "Gach cluiche",
    keywords: &["cluichí", "cluiche", "cluichi"],
};

const HR: GamesText = GamesText {
    section: "Igre",
    list_all: "Sve igre",
    keywords: &["igre", "igra"],
};

const HU: GamesText = GamesText {
    section: "Játékok",
    list_all: "Összes játék",
    keywords: &["játékok", "játék"],
};

const IT: GamesText = GamesText {
    section: "Giochi",
    list_all: "Tutti i giochi",
    keywords: &["giochi", "gioco"],
};

const LT: GamesText = GamesText {
    section: "Žaidimai",
    list_all: "Visi žaidimai",
    keywords: &["žaidimai", "žaidimas"],
};

const LV: GamesText = GamesText {
    section: "Spēles",
    list_all: "Visas spēles",
    keywords: &["spēles", "spēle"],
};

const MT: GamesText = GamesText {
    section: "Logħob",
    list_all: "Il-logħob kollu",
    keywords: &["logħob", "logħba"],
};

const NL: GamesText = GamesText {
    section: "Games",
    list_all: "Alle games",
    keywords: &["games", "game", "spellen", "spel"],
};

const PL: GamesText = GamesText {
    section: "Gry",
    list_all: "Wszystkie gry",
    keywords: &["gry", "gra"],
};

const PT: GamesText = GamesText {
    section: "Jogos",
    list_all: "Todos os jogos",
    keywords: &["jogos", "jogo"],
};

const RO: GamesText = GamesText {
    section: "Jocuri",
    list_all: "Toate jocurile",
    keywords: &["jocuri", "joc"],
};

const SK: GamesText = GamesText {
    section: "Hry",
    list_all: "Všetky hry",
    keywords: &["hry", "hra"],
};

const SL: GamesText = GamesText {
    section: "Igre",
    list_all: "Vse igre",
    keywords: &["igre", "igra"],
};

const SV: GamesText = GamesText {
    section: "Spel",
    list_all: "Alla spel",
    keywords: &["spel"],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_are_lower_case() {
        for lang in Lang::ALL {
            let t = of(lang);
            assert!(!t.section.is_empty() && !t.list_all.is_empty(), "{lang:?}");
            assert!(!t.keywords.is_empty(), "{lang:?}");
            assert!(
                t.keywords.iter().all(|k| k.to_lowercase() == *k),
                "{lang:?}"
            );
        }
    }
}
