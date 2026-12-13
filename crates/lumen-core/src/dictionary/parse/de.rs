//! de.wiktionary.org: `== Haus ({{Sprache|Deutsch}}) ==`, parts of speech
//! as `=== {{Wortart|Substantiv|Deutsch}}, {{n}} ===`, then blocks
//! introduced by a lone template: `{{Bedeutungen}}` lists the senses as
//! `:[1] …`, `{{Beispiele}}` the examples as `:[1] …`, by sense number.

use super::{
    Builder, Cleaner, Page, Template, block, etymology, heading, ipa, logical_lines, lone_template,
    section, templates,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Senses,
    Examples,
    Other,
}

pub(super) fn parse(wikitext: &str, page: &str) -> Page {
    let Some(text) = section(
        wikitext,
        |l| heading(l).is_some_and(|(level, h)| level == 2 && h.contains("{{Sprache|Deutsch}}")),
        |l| heading(l).is_some_and(|(level, _)| level == 2),
    ) else {
        return Page::default();
    };
    let cleaner = Cleaner::new(page, template);
    let mut builder = Builder::default();
    let mut part = Block::Other;
    let lines = logical_lines(text);
    for line in &lines {
        if let Some((_, title)) = heading(line) {
            builder.part_of_speech(part_of_speech(title));
            part = Block::Other;
            continue;
        }
        if let Some(t) = lone_template(line)
            && t.args.is_empty()
        {
            part = match t.name {
                "Bedeutungen" => Block::Senses,
                "Beispiele" => Block::Examples,
                _ => Block::Other,
            };
            continue;
        }
        let Some((label, body)) = numbered(line) else {
            continue;
        };
        match part {
            Block::Senses => builder.sense(Some(label), &cleaner.clean(body)),
            Block::Examples => {
                // `[1, 2]` or `[1–3]`: the first sense.
                let first = label.split([',', '–', '-', ' ']).next().unwrap_or(label);
                builder.example_for(first, &cleaner.clean(body));
            }
            Block::Other => {}
        }
    }
    Page {
        entries: builder.finish(),
        pronunciation: lines.iter().find_map(|line| {
            templates(line)
                .into_iter()
                .find(|t| t.name == "Lautschrift")
                .and_then(|t| ipa(t.pos(0)?))
        }),
        etymology: etymology(
            &cleaner,
            &block(
                &lines,
                |l| l.trim() == "{{Herkunft}}",
                |l| heading(l).is_some() || lone_template(l).is_some_and(|t| t.args.is_empty()),
            ),
        ),
    }
}

/// `:[12] text` → (`12`, `text`).
fn numbered(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(":[")?;
    let (label, body) = rest.split_once(']')?;
    (!label.is_empty()).then(|| (label.trim(), body))
}

/// The part of speech in `{{Wortart|Substantiv|Deutsch}}, {{n}}`.
fn part_of_speech(title: &str) -> Option<String> {
    let start = title.find("{{Wortart|")? + 2;
    let end = start + title[start..].find("}}")?;
    let t = Template::parse(&title[start..end]);
    t.pos(0).map(str::to_owned)
}

fn template(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
    match t.name {
        // The page already writes them in italics: ''{{Ü|goh|hūs}}''.
        "Ü" => c.arg(t, 1),
        "Üt" => c.arg(t, 2).or_else(|| c.arg(t, 1)),
        "K" => c.labels(t, 0),
        "Pl." | "Sg." => Some(t.name.to_owned()),
        "WP" | "w" => c.arg(t, 1).or_else(|| c.arg(t, 0)),
        // {{ugs.}}, {{va.}}, {{übertr.}}: usage abbreviations.
        name if name.ends_with('.') && !name.contains(' ') => Some(format!("({name})")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haus() {
        let entries = parse(include_str!("../fixtures/de_Haus.wikitext"), "Haus").entries;
        let noun = &entries[0];
        assert_eq!(noun.part_of_speech, "Substantiv");
        assert_eq!(
            noun.senses[0].definition,
            "zu einem bestimmten Zweck erbautes Gebäude"
        );
        assert_eq!(
            noun.senses[3].definition,
            "(ugs.) Gesamtheit der Bewohner in dem unter [2] beschriebenen Gebäude"
        );
        assert!(
            noun.senses[0]
                .example
                .as_deref()
                .is_some_and(|e| e.starts_with("„‚Wir dürften in München")),
            "{:?}",
            noun.senses[0].example
        );
        assert!(
            noun.senses[11]
                .definition
                .ends_with("Zuordnung zu einem Planeten")
        );
        assert!(noun.senses.iter().all(|s| !s.definition.contains("<ref")));
    }

    #[test]
    fn pronunciation_and_origin() {
        let page = parse(include_str!("../fixtures/de_Haus.wikitext"), "Haus");
        assert_eq!(page.pronunciation.as_deref(), Some("haʊ̯s"));
        let origin = page.etymology.expect("an etymology");
        assert!(
            origin.text.starts_with("Bei dem Wort handelt es sich um"),
            "{}",
            origin.text
        );
    }
}
