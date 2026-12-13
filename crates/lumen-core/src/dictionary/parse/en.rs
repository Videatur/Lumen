//! en.wiktionary.org: `==English==`, parts of speech as `===Noun===` (or
//! deeper under `===Etymology 1===`), senses as `# …`, usage examples as
//! `#: {{ux|en|…}}`. Quotations (`#*`) are left out: they are long and
//! mostly bibliography.

use super::{
    Builder, Cleaner, Page, Template, block, etymology, heading, ipa, list_item, logical_lines,
    section, templates,
};

/// Headings that hold senses.
const PARTS_OF_SPEECH: &[&str] = &[
    "noun",
    "verb",
    "adjective",
    "adverb",
    "pronoun",
    "preposition",
    "postposition",
    "conjunction",
    "interjection",
    "determiner",
    "article",
    "numeral",
    "number",
    "proper noun",
    "particle",
    "prefix",
    "suffix",
    "affix",
    "phrase",
    "prepositional phrase",
    "proverb",
    "idiom",
    "contraction",
    "symbol",
    "letter",
    "abbreviation",
    "initialism",
    "acronym",
];

pub(super) fn parse(wikitext: &str, page: &str) -> Page {
    let Some(text) = section(
        wikitext,
        |l| heading(l) == Some((2, "English")),
        |l| heading(l).is_some_and(|(level, _)| level == 2),
    ) else {
        return Page::default();
    };
    let cleaner = Cleaner::new(page, template);
    let mut builder = Builder::default();
    let lines = logical_lines(text);
    for line in &lines {
        if let Some((_, title)) = heading(line) {
            let known = PARTS_OF_SPEECH.contains(&title.to_lowercase().as_str());
            builder.part_of_speech(known.then(|| title.to_owned()));
            continue;
        }
        match list_item(line) {
            Some(("#", body)) => builder.sense(None, &cleaner.clean(body)),
            Some(("#:", body)) => builder.example(&cleaner.clean(body)),
            _ => {}
        }
    }
    Page {
        entries: builder.finish(),
        pronunciation: lines.iter().find_map(|line| {
            templates(line)
                .into_iter()
                .find(|t| t.key() == "ipa" && t.pos(0) == Some("en"))
                .and_then(|t| ipa(t.pos(1)?))
        }),
        etymology: etymology(
            &cleaner,
            &block(
                &lines,
                |l| heading(l).is_some_and(|(_, h)| h.starts_with("Etymology")),
                |l| heading(l).is_some(),
            ),
        ),
    }
}

fn template(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
    let key = t.key();
    match key.as_str() {
        // Etymology: {{inh|en|ang|hūs|t=house}} → Old English ''hūs'' (“house”)
        "inh" | "inh+" | "der" | "der+" | "bor" | "bor+" | "lbor" | "uder" | "lder" => origin(t, 1),
        "cog" | "ncog" | "noncog" => origin(t, 0),
        "m" | "mention" => c.arg(t, 1).map(|w| {
            let gloss = t.named("t").or_else(|| t.named("gloss"));
            gloss.map_or_else(|| format!("''{w}''"), |g| format!("''{w}'' (“{g}”)"))
        }),
        "lb" | "lbl" | "label" | "tlb" | "term-label" => c.labels(t, 1),
        "q" | "qual" | "qualifier" | "i" | "gloss" | "gl" | "s" | "sense" => c.labels(t, 0),
        "l" | "ll" | "link" | "l-self" => c.arg(t, 2).or_else(|| c.arg(t, 1)),
        "w" | "pedia" | "taxlink" | "vern" | "non-gloss definition" | "n-g" | "ngd" | "nb" => {
            c.arg(t, 1).or_else(|| c.arg(t, 0))
        }
        "ux" | "uxi" | "usex" => c.arg(t, 1),
        "1" | "cap" => c.arg(t, 0).map(|a| super::capitalize(&a)),
        "..." | "nb..." => Some("…".into()),
        // {{plural of|en|house}}, {{alternative form of|en|…}}
        name if name.ends_with(" of") => c.arg(t, 1).map(|word| format!("{name} {word}")),
        _ => None,
    }
}

/// `{{inh|en|ang|hūs|t=house}}`: the language at `lang`, then the word and
/// its gloss.
fn origin(t: &Template<'_>, lang: usize) -> Option<String> {
    let name = t.pos(lang).and_then(language);
    let word = t.pos(lang + 1).map(|w| format!("''{w}''"));
    let gloss = t
        .named("t")
        .or_else(|| t.named("gloss"))
        .or_else(|| t.pos(lang + 3))
        .map(|g| format!("(“{g}”)"));
    let parts: Vec<String> = [name.map(str::to_owned), word, gloss]
        .into_iter()
        .flatten()
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn language(code: &str) -> Option<&'static str> {
    Some(match code {
        "enm" => "Middle English",
        "ang" => "Old English",
        "gmw-pro" => "Proto-West Germanic",
        "gem-pro" => "Proto-Germanic",
        "ine-pro" => "Proto-Indo-European",
        "la" => "Latin",
        "LL" => "Late Latin",
        "ML." => "Medieval Latin",
        "fro" => "Old French",
        "frm" => "Middle French",
        "xno" => "Anglo-Norman",
        "fr" => "French",
        "grc" => "Ancient Greek",
        "non" => "Old Norse",
        "goh" => "Old High German",
        "odt" => "Old Dutch",
        "dum" => "Middle Dutch",
        "nl" => "Dutch",
        "de" => "German",
        "it" => "Italian",
        "es" => "Spanish",
        "ar" => "Arabic",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn house() {
        let entries = parse(include_str!("../fixtures/en_house.wikitext"), "house").entries;
        let noun = &entries[0];
        assert_eq!(noun.part_of_speech, "Noun");
        assert_eq!(
            noun.senses[0].definition,
            "A structure built or serving as an abode of human beings."
        );
        assert_eq!(
            noun.senses[0].example.as_deref(),
            Some("This is my house and my family's ancestral home.")
        );
        assert_eq!(
            noun.senses[1].definition,
            "A container; a thing which houses another."
        );
        assert_eq!(
            noun.senses[2].definition,
            "(uncountable) Size and quality of residential accommodations; housing."
        );
        assert!(entries.iter().any(|e| e.part_of_speech == "Verb"));
    }

    #[test]
    fn pronunciation_and_origin() {
        let page = parse(include_str!("../fixtures/en_house.wikitext"), "house");
        assert_eq!(page.pronunciation.as_deref(), Some("haʊ̯s"));
        let origin = page.etymology.expect("an etymology");
        assert!(
            origin
                .text
                .starts_with("From Middle English hous, hus, from Old English hūs (“dwelling"),
            "{}",
            origin.text
        );
        let first_italic = origin.italic.first().expect("a cited form").clone();
        assert_eq!(&origin.text[first_italic], "hous");
    }
}
