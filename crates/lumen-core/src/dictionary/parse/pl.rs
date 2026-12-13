//! pl.wiktionary.org: `== dom ({{język polski}}) ==`, then blocks
//! introduced by a lone template: `{{znaczenia}}` holds the part of speech
//! in italics (`''rzeczownik, rodzaj męskorzeczowy''`) followed by the
//! senses as `: (1.1) …`; `{{przykłady}}` the examples as `: (1.1) …`.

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
        |l| heading(l).is_some_and(|(level, h)| level == 2 && h.contains("{{język polski}}")),
        |l| heading(l).is_some_and(|(level, _)| level == 2),
    ) else {
        return Page::default();
    };
    let cleaner = Cleaner::new(page, template);
    let mut builder = Builder::default();
    let mut part = Block::Other;
    let lines = logical_lines(text);
    for line in &lines {
        if let Some(t) = lone_template(line)
            && t.args.is_empty()
        {
            part = match t.name {
                "znaczenia" => Block::Senses,
                "przykłady" => Block::Examples,
                _ => Block::Other,
            };
            continue;
        }
        if part == Block::Senses && line.starts_with("''") {
            builder.part_of_speech(Some(cleaner.clean(line)));
            continue;
        }
        let Some((label, body)) = numbered(line) else {
            continue;
        };
        match part {
            Block::Senses => builder.sense(Some(label), &cleaner.clean(body)),
            Block::Examples => {
                // A translation may follow an arrow.
                let body = body.split('→').next().unwrap_or(body);
                builder.example_for(label, &cleaner.clean(body));
            }
            Block::Other => {}
        }
    }
    let origin = block(
        &lines,
        |l| l.trim() == "{{etymologia}}",
        |l| heading(l).is_some() || lone_template(l).is_some_and(|t| t.args.is_empty()),
    );
    Page {
        entries: builder.finish(),
        pronunciation: lines.iter().find_map(|line| {
            templates(line)
                .into_iter()
                .find(|t| t.name == "IPA3")
                .and_then(|t| ipa(t.pos(0)?))
        }),
        // Only the origin: the next lines list derived names.
        etymology: etymology(&cleaner, &origin[..origin.len().min(1)]),
    }
}

/// `: (1.1) text` → (`1.1`, `text`).
fn numbered(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(':')?.trim_start().strip_prefix('(')?;
    let (label, body) = rest.split_once(')')?;
    (!label.is_empty() && label.chars().all(|c| c.is_ascii_digit() || c == '.'))
        .then_some((label, body))
}

fn template(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
    match t.name {
        // {{etym|prasł|*domъ}} → prasł. ''*domъ''
        "etym" | "etymn" => {
            let word = c.arg(t, 1).map_or_default(|w| format!(" ''{w}''"));
            return Some(format!("{}.{word}", t.pos(0)?));
        }
        "por" => return Some("por.".into()),
        _ => {}
    }
    // {{archit}}, {{przest}}: usage and domain abbreviations.
    let abbreviation = t.args.is_empty()
        && !matches!(t.name, "lp" | "lm")
        && t.name.chars().all(char::is_alphabetic);
    abbreviation.then(|| format!("({}.)", t.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dom() {
        let entries = parse(include_str!("../fixtures/pl_dom.wikitext"), "dom").entries;
        let noun = &entries[0];
        assert_eq!(noun.part_of_speech, "rzeczownik, rodzaj męskorzeczowy");
        assert_eq!(
            noun.senses[0].definition,
            "(archit.) (urb.) oddzielny budynek mieszkalny"
        );
        assert_eq!(
            noun.senses[0].example.as_deref(),
            Some("W mieście wyrosło wiele nowych domów.")
        );
        assert_eq!(
            noun.senses[3].definition,
            "(herald.) ród, rodzina, dynastia"
        );
        assert_eq!(
            noun.senses[3].example.as_deref(),
            Some("Jestem Joanna Kowalska, z domu Nowak.")
        );
    }

    #[test]
    fn pronunciation_and_origin() {
        let page = parse(include_str!("../fixtures/pl_dom.wikitext"), "dom");
        assert_eq!(page.pronunciation.as_deref(), Some("dɔ̃m"));
        let origin = page.etymology.expect("an etymology");
        assert!(
            origin
                .text
                .starts_with("prasł. *domъ < praindoeur. *domus, por. łac. domus"),
            "{}",
            origin.text
        );
        let first_italic = origin.italic.first().expect("a cited form").clone();
        assert_eq!(&origin.text[first_italic], "*domъ");
    }
}
