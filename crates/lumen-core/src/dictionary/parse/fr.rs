//! fr.wiktionary.org: `== {{langue|fr}} ==`, parts of speech as
//! `=== {{S|nom|fr}} ===`, senses as `# …`, examples as
//! `#* {{exemple|…|lang=fr}}` (or plain italics).

use std::fmt::Write as _;

use super::{
    Builder, Cleaner, Page, Template, block, etymology, heading, ipa, list_item, logical_lines,
    section, templates,
};

pub(super) fn parse(wikitext: &str, page: &str) -> Page {
    let Some(text) = section(
        wikitext,
        |l| {
            heading(l).is_some_and(|(level, h)| level == 2 && h.replace(' ', "") == "{{langue|fr}}")
        },
        |l| heading(l).is_some_and(|(level, _)| level == 2),
    ) else {
        return Page::default();
    };
    let cleaner = Cleaner::new(page, template);
    let mut builder = Builder::default();
    let lines = logical_lines(text);
    for line in &lines {
        if let Some((level, title)) = heading(line) {
            builder.part_of_speech(if level == 3 {
                part_of_speech(title)
            } else {
                None
            });
            continue;
        }
        match list_item(line) {
            Some(("#", body)) => builder.sense(None, &cleaner.clean(body)),
            Some(("#*", body)) => builder.example(&cleaner.clean(body)),
            _ => {}
        }
    }
    Page {
        entries: builder.finish(),
        pronunciation: lines.iter().find_map(|line| {
            templates(line)
                .into_iter()
                .find(|t| t.name == "pron" && t.pos(1) == Some("fr"))
                .and_then(|t| ipa(t.pos(0)?))
        }),
        etymology: etymology(
            &cleaner,
            &block(
                &lines,
                |l| heading(l).is_some_and(|(_, h)| h.replace(' ', "") == "{{S|étymologie}}"),
                |l| heading(l).is_some(),
            ),
        ),
    }
}

/// `{{S|nom|fr}}` → "nom"; `{{S|étymologie}}` has no language.
fn part_of_speech(title: &str) -> Option<String> {
    let inner = title.strip_prefix("{{")?.strip_suffix("}}")?;
    let t = Template::parse(inner);
    if t.name != "S" || t.pos(1) != Some("fr") {
        return None;
    }
    let pos = t.pos(0)?;
    Some(if t.pos(2) == Some("flexion") {
        format!("{pos} (forme fléchie)")
    } else {
        pos.to_owned()
    })
}

fn template(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
    match t.key().as_str() {
        "étyl" => {
            let word = t.named("mot").or_else(|| t.pos(2));
            let mut out = language(t.pos(0)?).unwrap_or_default().to_owned();
            if let Some(word) = word {
                let _ = write!(out, " ''{}''", c.clean(word));
            }
            if let Some(sense) = t.named("sens") {
                let _ = write!(out, " (« {} »)", c.clean(sense));
            }
            Some(out)
        }
        "date" => c.arg(t, 0).map(|d| format!("({d})")),
        "exemple" | "ébauche-exe" | "lien" | "l" | "nobr" | "smcp" | "petites capitales" => {
            c.arg(t, 0)
        }
        "w" | "ws" | "lang" => c.arg(t, 1).or_else(|| c.arg(t, 0)),
        "term" | "terme" => c.arg(t, 0).map(|a| format!("({a})")),
        "e" | "er" | "re" | "ème" => Some(t.key()),
        "siècle" | "siècle2" => c.arg(t, 0),
        _ => context_label(t),
    }
}

/// `{{figuré|fr}}`, `{{édifices|fr}}`: a usage or domain label.
fn context_label(t: &Template<'_>) -> Option<String> {
    let mut positional = t.positional();
    let only = positional.next()?;
    (only == "fr" && positional.next().is_none()).then(|| format!("({})", t.name))
}

fn language(code: &str) -> Option<&'static str> {
    Some(match code {
        "la" => "latin",
        "frm" => "moyen français",
        "fro" => "ancien français",
        "grc" => "grec ancien",
        "frk" => "francique",
        "en" => "anglais",
        "it" => "italien",
        "de" => "allemand",
        "es" => "espagnol",
        "ar" => "arabe",
        "nl" => "néerlandais",
        "oc" => "occitan",
        "gaulois" | "gaul" => "gaulois",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maison() {
        let entries = parse(include_str!("../fixtures/fr_maison.wikitext"), "maison").entries;
        let noun = &entries[0];
        assert_eq!(noun.part_of_speech, "nom");
        assert_eq!(
            noun.senses[0].definition,
            "(édifices) Bâtiment servant de logis, d’habitation, de demeure."
        );
        assert!(
            noun.senses[0]
                .example
                .as_deref()
                .is_some_and(|e| e.starts_with("Les maisons peuvent brûler")),
            "{:?}",
            noun.senses[0].example
        );
        assert_eq!(
            noun.senses[2].definition,
            "(par métonymie) Maisonnée, famille."
        );
        assert!(entries.iter().any(|e| e.part_of_speech == "adjectif"));
    }

    #[test]
    fn pronunciation_and_origin() {
        let page = parse(include_str!("../fixtures/fr_maison.wikitext"), "maison");
        assert_eq!(page.pronunciation.as_deref(), Some("me.zɔ̃"));
        let origin = page.etymology.expect("an etymology");
        assert!(
            origin
                .text
                .starts_with("(vers 980) Du moyen français maison"),
            "{}",
            origin.text
        );
        let first_italic = origin.italic.first().expect("a cited form").clone();
        assert_eq!(&origin.text[first_italic], "maison");
    }
}
