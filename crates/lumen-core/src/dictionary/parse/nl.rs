//! nl.wiktionary.org: `{{=nld=}}`, parts of speech as `{{-noun-|nld}}`,
//! senses as `#…`, examples as `{{bijv-1|…}}` lines below.

use super::{
    Builder, Cleaner, Page, Template, block, etymology, ipa, list_item, logical_lines,
    lone_template, section, templates,
};

/// `{{=nld=}}`, `{{=eng=}}`: the start of a language.
fn is_language(line: &str) -> bool {
    let line = line.trim();
    line.len() > "{{==}}".len()
        && line.starts_with("{{=")
        && line.ends_with("=}}")
        && !line[3..line.len() - 3].contains(['|', '='])
}

pub(super) fn parse(wikitext: &str, page: &str) -> Page {
    let Some(text) = section(wikitext, |l| l.trim() == "{{=nld=}}", is_language) else {
        return Page::default();
    };
    let cleaner = Cleaner::new(page, template);
    let mut builder = Builder::default();
    let lines = logical_lines(text);
    for line in &lines {
        if let Some(t) = lone_template(line) {
            if t.name.len() > 2 && t.name.starts_with('-') && t.name.ends_with('-') {
                if t.positional().last() == Some("nld") {
                    builder.part_of_speech(Some(part_of_speech(t.name)));
                } else if t.args.is_empty() {
                    // {{-syn-}}, {{-trans-}}: no more senses.
                    builder.part_of_speech(None);
                }
            } else if t.name.starts_with("bijv-")
                && let Some(example) = cleaner.arg(&t, 0)
            {
                builder.example(&example);
            }
            continue;
        }
        match list_item(line) {
            Some(("#", body)) => builder.sense(None, &cleaner.clean(body)),
            Some(("#:", body)) => builder.example(&cleaner.clean(body)),
            _ => {}
        }
    }
    let pronunciation = ["IPA-nl-standaard", "IPA"].into_iter().find_map(|name| {
        lines.iter().find_map(|line| {
            templates(line)
                .into_iter()
                .find(|t| t.name == name)
                .and_then(|t| ipa(t.pos(0)?))
        })
    });
    Page {
        entries: builder.finish(),
        pronunciation,
        etymology: etymology(
            &cleaner,
            &block(
                &lines,
                |l| l.trim() == "{{-etym-}}",
                |l| {
                    lone_template(l)
                        .is_some_and(|t| t.name.starts_with('-') || t.name.starts_with('='))
                },
            ),
        ),
    }
}

fn part_of_speech(name: &str) -> String {
    let name = name.trim_matches('-');
    match name {
        "noun" => "zelfstandig naamwoord",
        "verb" => "werkwoord",
        "adjc" => "bijvoeglijk naamwoord",
        "adverb" => "bijwoord",
        "prep" => "voorzetsel",
        "conj" => "voegwoord",
        "pronoun" => "voornaamwoord",
        "pers-pronoun" => "persoonlijk voornaamwoord",
        "num" => "telwoord",
        "art" => "lidwoord",
        "interj" => "tussenwerpsel",
        "name" | "prop" | "propn" => "eigennaam",
        "abbr" => "afkorting",
        "phrase" => "uitdrukking",
        "prefix" => "voorvoegsel",
        "suffix" => "achtervoegsel",
        "verb-form" => "vervoeging",
        "noun-form" | "adjc-form" => "verbogen vorm",
        other => other,
    }
    .to_owned()
}

fn template(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
    match t.key().as_str() {
        "erfwoord" | "leenwoord" | "afleiding" | "samenstelling" => Some(t.name.to_owned()),
        "q" => c.arg(t, 0).map(|w| format!("''{w}''")),
        "dum" => Some("Middelnederlands".into()),
        "odt" => Some("Oudnederlands".into()),
        "la" => Some("Latijn".into()),
        "fr" => Some("Frans".into()),
        "en" => Some("Engels".into()),
        "de" => Some("Duits".into()),
        "gem" | "gem-pro" => Some("Protogermaans".into()),
        "pn" => Some(c.page.to_owned()),
        "w" | "l" => c.arg(t, 1).or_else(|| c.arg(t, 0)),
        _ => {
            // {{bouwkunde|nld}}: a domain label.
            let mut positional = t.positional();
            let only = positional.next()?;
            (only == "nld" && positional.next().is_none()).then(|| format!("({})", t.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huis() {
        let entries = parse(include_str!("../fixtures/nl_huis.wikitext"), "huis").entries;
        let noun = &entries[0];
        assert_eq!(noun.part_of_speech, "zelfstandig naamwoord");
        assert_eq!(
            noun.senses[0].definition,
            "(bouwkunde), (wonen) gebouw bestemd om in te wonen"
        );
        assert_eq!(
            noun.senses[0].example.as_deref(),
            Some("Zij wonen in een groot huis.")
        );
        assert_eq!(noun.senses.len(), 7);
    }

    #[test]
    fn pronunciation_and_origin() {
        let page = parse(include_str!("../fixtures/nl_huis.wikitext"), "huis");
        assert_eq!(page.pronunciation.as_deref(), Some("hœys"));
        let origin = page.etymology.expect("an etymology");
        assert!(
            origin
                .text
                .starts_with("erfwoord, via Middelnederlands huus van Oudnederlands hus"),
            "{}",
            origin.text
        );
        let first_italic = origin.italic.first().expect("a cited form").clone();
        assert_eq!(&origin.text[first_italic], "huus");
    }
}
