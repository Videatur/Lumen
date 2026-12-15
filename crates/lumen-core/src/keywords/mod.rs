//! The reference of the launcher's keywords, shown in the settings view.
//!
//! Nothing here is a list of its own: every word is read from the tables
//! the parsers use (commands, snippets, notes, timers, weather, world
//! clock, dictionary, Wikipedia, flights, converter, file types), so a
//! keyword added to a feature shows up here by itself. Headings and labels
//! are in the interface language, the keywords in the language chosen.

mod text;

pub use text::{KeywordsText, of, text};

use crate::file_date::{self, Period};
use crate::file_filter::{FOLDER_PREFIX, FileKind};
use crate::i18n::{self, CommandText, Lang};
use crate::{
    SnippetCommand, SystemCommand, clipboard, days, dictionary, flight, games, notes, stocks,
    timers, wiki, world_clock,
};

/// The built-in quicklinks: the keyword, then the text searched.
fn quicklinks_section(lang: Lang) -> Section {
    Section {
        icon: "🔗",
        title: crate::quicklinks::text().section,
        entries: crate::quicklinks::Builtin::ALL
            .into_iter()
            .map(|link| Entry {
                label: link.label(),
                words: link
                    .keywords_in(lang)
                    .into_iter()
                    .map(|k| format!("{k} {BLANK}"))
                    .collect(),
            })
            .collect(),
    }
}

/// Stands for the text the user types around a keyword.
pub const BLANK: &str = "…";

/// A feature and the words that trigger it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub icon: &'static str,
    /// In the interface language.
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

/// One line of a section: what it does and the words that do it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// In the interface language.
    pub label: &'static str,
    /// In the chosen language, with [`BLANK`] where the user's text goes.
    pub words: Vec<String>,
}

/// Every keyword of `lang`, by feature.
pub fn catalog(lang: Lang) -> Vec<Section> {
    let ui = i18n::t();
    let kw = lang.messages();
    let labels = text();
    let mut sections = launcher_sections(ui, kw, lang, labels);
    sections.extend(lookup_sections(kw, lang, labels));
    sections.extend(other_sections(ui, kw, labels));
    sections.push(quicklinks_section(lang));
    sections.push(date_section(lang, labels));
    sections.extend(days_section(lang));

    for section in &mut sections {
        section.entries.retain(|e| !e.words.is_empty());
    }
    sections.retain(|s| !s.entries.is_empty());
    sections
}

/// Commands, snippets, games, notes, clipboard history and timers.
fn launcher_sections(
    ui: &'static i18n::Messages,
    kw: &'static i18n::Messages,
    lang: Lang,
    labels: &'static KeywordsText,
) -> Vec<Section> {
    let mut sections = vec![
        Section {
            icon: "⚡",
            title: ui.section_commands,
            entries: SystemCommand::ALL
                .into_iter()
                .map(|c| command(c.text(ui).title, c.text(kw)))
                .collect(),
        },
        Section {
            icon: "🧩",
            title: ui.snippets.section,
            entries: [SnippetCommand::Create, SnippetCommand::Manage]
                .into_iter()
                .map(|c| command(c.text(ui).title, c.text(kw)))
                .collect(),
        },
    ];

    // English is always understood besides the chosen language.
    let mut game_words: Vec<String> = Vec::new();
    for word in games::of(lang)
        .keywords
        .iter()
        .chain(games::of(Lang::En).keywords)
    {
        if !game_words.iter().any(|w| w == word) {
            game_words.push((*word).to_owned());
        }
    }
    sections.push(Section {
        icon: "🎮",
        title: games::text().section,
        entries: vec![Entry {
            label: games::text().list_all,
            words: game_words,
        }],
    });

    let (n_ui, n) = (notes::text(), notes::of(lang));
    sections.push(Section {
        icon: "📝",
        title: n_ui.section,
        entries: vec![
            command(n_ui.create.title, &n.create),
            command(n_ui.open.title, &n.open),
        ],
    });

    let (c_ui, c) = (clipboard::text(), clipboard::of(lang));
    sections.push(Section {
        icon: "📋",
        title: c_ui.section,
        entries: vec![
            command(c_ui.open.title, &c.open),
            command(c_ui.clear.title, &c.clear),
        ],
    });

    let (t_ui, t) = (timers::text(), timers::of(lang));
    sections.push(Section {
        icon: "⏱️",
        title: t_ui.section,
        entries: vec![
            command(t_ui.timer.title, &t.timer),
            command(t_ui.stopwatch.title, &t.stopwatch),
            command(t_ui.alarm.title, &t.alarm),
            between(labels.time, t.at_words.iter().copied()),
        ],
    });
    sections
}

/// Weather, world clock, dictionary, Wikipedia, flights, stocks,
/// translation and maps.
fn lookup_sections(
    kw: &'static i18n::Messages,
    lang: Lang,
    labels: &'static KeywordsText,
) -> Vec<Section> {
    let ui = i18n::t();
    let mut sections = Vec::new();
    sections.push(Section {
        icon: "🌤️",
        title: ui.section_weather,
        entries: around(
            labels,
            kw.weather_prefixes.iter().map(|(p, _)| *p),
            kw.weather_suffixes.iter().copied(),
            kw.weather_prepositions.iter().copied(),
        ),
    });

    let clock = world_clock::of(lang);
    sections.push(Section {
        icon: "🕒",
        title: world_clock::text().section,
        entries: around(
            labels,
            clock.prefixes.iter().copied(),
            clock.suffixes.iter().copied(),
            clock.prepositions.iter().copied(),
        ),
    });

    let dict = dictionary::of(lang);
    sections.push(Section {
        icon: "📖",
        title: dictionary::text().section,
        entries: around(
            labels,
            dict.prefixes.iter().copied(),
            dict.suffixes.iter().copied(),
            std::iter::empty(),
        ),
    });

    sections.push(Section {
        icon: "🌐",
        title: wiki::text().section,
        entries: around(
            labels,
            wiki::of(lang).prefixes.iter().copied(),
            std::iter::empty(),
            std::iter::empty(),
        ),
    });

    sections.push(Section {
        icon: "✈️",
        title: flight::text().section,
        entries: around(
            labels,
            flight::of(lang).prefixes.iter().copied(),
            std::iter::empty(),
            std::iter::empty(),
        ),
    });

    let stock = stocks::of(lang);
    sections.push(Section {
        icon: "📈",
        title: stocks::text().section,
        entries: around(
            labels,
            stock.prefixes.iter().copied(),
            stock.prefixes.iter().copied(),
            std::iter::empty(),
        ),
    });

    sections.push(translate_section(lang));

    let map = crate::maps::of(lang);
    sections.push(Section {
        icon: "📍",
        title: crate::maps::text().section,
        entries: around(
            labels,
            map.prefixes.iter().copied(),
            map.suffixes.iter().copied(),
            std::iter::empty(),
        ),
    });

    sections.push(Section {
        icon: "🎞️",
        title: crate::gifs::SECTION,
        entries: around(
            labels,
            crate::gifs::KEYWORDS.iter().copied(),
            std::iter::empty(),
            std::iter::empty(),
        ),
    });

    sections.push(Section {
        icon: "😀",
        title: crate::emoji::SECTION,
        entries: around(
            labels,
            crate::emoji::KEYWORDS.iter().copied(),
            std::iter::empty(),
            std::iter::empty(),
        ),
    });

    sections
}

/// `traduci in …`, `traduci dall'…`: each verb with the first word for
/// "into" and for "from", or alone where endings say it (`käännä …`).
fn translate_section(lang: Lang) -> Section {
    let t = crate::translate::of(lang);
    let join = |verb: &str, word: &str| {
        if word.ends_with(['\'', '-']) {
            format!("{verb} {word}{BLANK}")
        } else {
            format!("{verb} {word} {BLANK}")
        }
    };
    let mut words = Vec::new();
    for verb in t.verbs.iter().take(2) {
        match (t.to.first(), t.from.first()) {
            (None, None) => words.push(format!("{verb} {BLANK}")),
            (to, from) => words.extend(to.into_iter().chain(from).map(|w| join(verb, w))),
        }
    }
    Section {
        icon: "🌐",
        title: crate::translate::text().section,
        entries: vec![Entry {
            label: crate::translate::text().section,
            words,
        }],
    }
}

/// Converter, calculator and file types.
fn other_sections(
    ui: &'static i18n::Messages,
    kw: &'static i18n::Messages,
    labels: &'static KeywordsText,
) -> Vec<Section> {
    let mut sections = vec![Section {
        icon: "🔄",
        title: ui.settings.group_converter,
        entries: vec![between(labels.between, kw.connectors.iter().copied())],
    }];

    if !kw.percent_of.is_empty() {
        sections.push(Section {
            icon: "🧮",
            title: ui.section_calculator,
            entries: vec![Entry {
                label: labels.percent,
                words: kw
                    .percent_of
                    .iter()
                    .map(|w| format!("{BLANK}% {w} {BLANK}"))
                    .collect(),
            }],
        });
    }

    let mut files: Vec<Entry> = FileKind::ALL
        .into_iter()
        .map(|k| command(k.text(ui).title, k.text(kw)))
        .collect();
    files.push(Entry {
        label: labels.extension,
        words: vec![".pdf".to_owned(), "pdf".to_owned(), ".docx".to_owned()],
    });
    files.push(Entry {
        label: labels.folders,
        words: vec![format!("{FOLDER_PREFIX}{BLANK}")],
    });
    sections.push(Section {
        icon: "📁",
        title: labels.file_types,
        entries: files,
    });
    sections
}

/// Dates of the file search ("file di ieri").
fn date_section(lang: Lang, labels: &'static KeywordsText) -> Section {
    let (ui, words) = (file_date::text(), file_date::of(lang));
    let mut entries: Vec<Entry> = Period::ALL
        .into_iter()
        .map(|period| Entry {
            label: period.label(),
            words: period
                .phrases(words)
                .iter()
                .map(|p| p.to_lowercase())
                .collect(),
        })
        .collect();
    entries.push(between(labels.linking, words.connectors.iter().copied()));
    entries.push(Entry {
        label: ui.files,
        words: words.markers.iter().map(|w| w.to_lowercase()).collect(),
    });
    Section {
        icon: "📅",
        title: ui.section,
        entries,
    }
}

/// Days until or since a date ("giorni al 25 dicembre").
fn days_section(lang: Lang) -> Option<Section> {
    let words = days::of(lang)?;
    let phrases = |heads: &[&str], links: &[&str]| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let (Some(short), Some(link)) = (heads.last(), links.last()) else {
            return out;
        };
        let mut push = |head: &str, link: &str| {
            let sep = if link.ends_with('\'') { "" } else { " " };
            let phrase = format!("{head} {link}{sep}{BLANK}");
            if !out.contains(&phrase) {
                out.push(phrase);
            }
        };
        for head in heads {
            push(head, link);
        }
        for link in links {
            push(short, link);
        }
        out
    };
    let mut entries = vec![
        Entry {
            label: days::text().until_label,
            words: phrases(words.until_heads, words.until_links),
        },
        Entry {
            label: days::text().since_label,
            words: phrases(words.since_heads, words.since_links),
        },
    ];
    entries.push(Entry {
        label: days::text().holidays_label,
        words: words
            .holidays
            .iter()
            .map(|(n, _, _)| (*n).to_owned())
            .collect(),
    });
    Some(Section {
        icon: "📆",
        title: days::text().section,
        entries,
    })
}

/// A command: its name in the chosen language and its extra keywords.
fn command(label: &'static str, text: &CommandText) -> Entry {
    let mut words = vec![text.title.to_lowercase()];
    for keyword in text.keywords {
        if !words.iter().any(|w| w == keyword) {
            words.push((*keyword).to_owned());
        }
    }
    Entry { label, words }
}

/// Words between two pieces of text ("… in …").
fn between<'a>(label: &'static str, words: impl Iterator<Item = &'a str>) -> Entry {
    Entry {
        label,
        words: words.map(|w| format!("{BLANK} {w} {BLANK}")).collect(),
    }
}

/// Words before the text, after it, and between the keyword and the text.
fn around<'a>(
    labels: &KeywordsText,
    before: impl Iterator<Item = &'a str>,
    after: impl Iterator<Item = &'a str>,
    linking: impl Iterator<Item = &'a str>,
) -> Vec<Entry> {
    vec![
        Entry {
            label: labels.before,
            words: before.map(|w| format!("{w} {BLANK}")).collect(),
        },
        Entry {
            label: labels.after,
            words: after.map(|w| format!("{BLANK} {w}")).collect(),
        },
        between(labels.linking, linking),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_keywords() {
        let _it = i18n::scoped(Lang::It);
        for lang in Lang::ALL {
            let sections = catalog(lang);
            assert!(sections.len() >= 10, "{lang:?}");
            for section in &sections {
                for entry in &section.entries {
                    assert!(!entry.label.is_empty(), "{lang:?}");
                    assert!(entry.words.iter().all(|w| !w.trim().is_empty()), "{lang:?}");
                }
            }
        }
    }

    /// The headings follow the interface, the keywords the chosen language.
    #[test]
    fn headings_in_interface_language() {
        let _it = i18n::scoped(Lang::It);
        let sections = catalog(Lang::De);
        let dict = sections.iter().find(|s| s.icon == "📖").unwrap();
        assert_eq!(dict.title, "Dizionario");
        assert_eq!(dict.entries[0].label, text().before);
        let weather = sections.iter().find(|s| s.icon == "🌤️").unwrap();
        assert!(
            weather.entries[0]
                .words
                .iter()
                .any(|w| w.starts_with("wetter"))
        );
        let games = sections.iter().find(|s| s.icon == "🎮").unwrap();
        assert_eq!(games.title, "Giochi");
        assert_eq!(games.entries[0].words, ["spiele", "spiel", "games", "game"]);
        let it = catalog(Lang::It);
        let dict = it.iter().find(|s| s.icon == "📖").unwrap();
        assert!(
            dict.entries[0]
                .words
                .contains(&format!("definisci {BLANK}"))
        );
    }
}
