//! it.wiktionary.org: `== {{-it-}} ==`, parts of speech as `{{-sost-|it}}`,
//! senses as `# …` and examples as `#* ''…''`. Some pages put a headword
//! line `# {{Pn|w}} ''f sing''` first; their senses are then `#*` and the
//! examples `#**`.

use super::{
    Builder, Cleaner, Page, Template, block, etymology, heading, ipa, list_item, logical_lines,
    lone_template, section, templates,
};

pub(super) fn parse(wikitext: &str, page: &str) -> Page {
    let Some(text) = section(
        wikitext,
        |l| heading(l).is_some_and(|(level, h)| level == 2 && h.replace(' ', "") == "{{-it-}}"),
        |l| heading(l).is_some_and(|(level, _)| level == 2),
    ) else {
        return Page::default();
    };
    let cleaner = Cleaner::new(page, template);
    let mut builder = Builder::default();
    let mut starred = false;
    let lines = logical_lines(text);
    for line in &lines {
        if let Some(t) = lone_template(line)
            && t.name.starts_with('-')
            && t.name.ends_with('-')
        {
            builder.part_of_speech(part_of_speech(&t));
            starred = false;
            continue;
        }
        let Some((marks, body)) = list_item(line) else {
            continue;
        };
        match marks {
            "#" if body.trim_start().starts_with("{{Pn") => starred = true,
            "#" => builder.sense(None, &cleaner.clean(body)),
            "#*" if starred => builder.sense(None, &cleaner.clean(body)),
            "#**" if starred => builder.example(&cleaner.clean(body)),
            "#*" | "#:" if !starred => builder.example(&cleaner.clean(body)),
            _ => {}
        }
    }
    Page {
        entries: builder.finish(),
        pronunciation: pronunciation(&lines),
        etymology: etymology(
            &cleaner,
            &block(
                &lines,
                |l| lone_template(l).is_some_and(|t| t.name == "-etim-"),
                |l| {
                    heading(l).is_some()
                        || lone_template(l)
                            .is_some_and(|t| t.name.starts_with('-') && t.name.ends_with('-'))
                },
            ),
        ),
    }
}

/// The IPA of standard Italian when the page gives several.
fn pronunciation(lines: &[String]) -> Option<String> {
    let mut found = lines.iter().flat_map(|line| {
        templates(line).into_iter().filter_map(move |t| {
            let ipa_text = match t.key().as_str() {
                "ipa" => t.pos(0),
                "audio" => t.pos(1).filter(|a| a.starts_with('/')),
                _ => None,
            }?;
            Some((line.contains("standard"), ipa(ipa_text)?))
        })
    });
    let first = found.next()?;
    if first.0 {
        return Some(first.1);
    }
    Some(
        found
            .find(|(standard, _)| *standard)
            .map_or(first.1, |(_, ipa)| ipa),
    )
}

/// `{{-sost-|it}}` → "sostantivo"; sections without the language
/// (`{{-sill-}}`, `{{-etim-}}`) end the senses.
fn part_of_speech(t: &Template<'_>) -> Option<String> {
    if t.pos(0) != Some("it") {
        return None;
    }
    let name = t.name.trim_matches('-');
    let known = match name {
        "sost" => "sostantivo",
        "agg" => "aggettivo",
        "verb" => "verbo",
        "avv" => "avverbio",
        "art" => "articolo",
        "prep" => "preposizione",
        "cong" => "congiunzione",
        "inter" => "interiezione",
        "pronome" => "pronome",
        "nome" => "nome proprio",
        "sigla" => "sigla",
        "acron" => "acronimo",
        "abbr" => "abbreviazione",
        "suff" => "suffisso",
        "pref" => "prefisso",
        "loc nom" => "locuzione nominale",
        "loc verb" => "locuzione verbale",
        "loc agg" => "locuzione aggettivale",
        "loc avv" => "locuzione avverbiale",
        "loc prep" => "locuzione prepositiva",
        "loc cong" => "locuzione congiuntiva",
        "loc inter" => "locuzione interiettiva",
        "agg num" => "aggettivo numerale",
        "agg poss" => "aggettivo possessivo",
        "agg dim" => "aggettivo dimostrativo",
        "pron poss" => "pronome possessivo",
        "pron dim" => "pronome dimostrativo",
        "pron rel" => "pronome relativo",
        "pron int" => "pronome interrogativo",
        "pron pers" => "pronome personale",
        "verb form" => "voce verbale",
        "sost form" | "agg form" => "forma flessa",
        other => other,
    };
    Some(known.to_owned())
}

fn template(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
    match t.key().as_str() {
        // Languages in the etymology: {{la}}.
        "la" if t.args.is_empty() => Some("latino".into()),
        "grc" if t.args.is_empty() => Some("greco antico".into()),
        "fr" if t.args.is_empty() => Some("francese".into()),
        "en" if t.args.is_empty() => Some("inglese".into()),
        "de" if t.args.is_empty() => Some("tedesco".into()),
        "es" if t.args.is_empty() => Some("spagnolo".into()),
        "ar" if t.args.is_empty() => Some("arabo".into()),
        "got" if t.args.is_empty() => Some("gotico".into()),
        "pn" => Some(c.page.to_owned()),
        "term" => c.arg(t, 0).map(|a| format!("({a})")),
        "fig" => Some("(figurato)".into()),
        "est" => Some("(per estensione)".into()),
        "lett" => Some("(letterario)".into()),
        "raro" => Some("(raro)".into()),
        "spreg" => Some("(spregiativo)".into()),
        "ant" => Some("(antico)".into()),
        "glossa" | "noun" | "nota" => c.arg(t, 0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casa() {
        let entries = parse(include_str!("../fixtures/it_casa.wikitext"), "casa").entries;
        assert_eq!(entries.len(), 1);
        let noun = &entries[0];
        assert_eq!(noun.part_of_speech, "sostantivo");
        assert_eq!(
            noun.senses[0].definition,
            "(architettura) edificio costruito per essere utilizzato come abitazione e composto \
             da uno o più piani, suddivisi in vani distinti, ognuno per un uso specifico"
        );
        assert_eq!(
            noun.senses[0].example.as_deref(),
            Some("un mio amico ha acquistato una bella casa in montagna")
        );
        assert!(
            noun.senses[1]
                .definition
                .starts_with("dimora di una persona")
        );
        assert!(noun.senses.len() >= 6);
        assert!(
            noun.senses
                .iter()
                .all(|s| !s.definition.contains("[[") && !s.definition.contains("{{"))
        );
    }

    #[test]
    fn plain_senses() {
        let text = "== {{-it-}} ==\n{{-sost-|it}}\n{{Pn|w}} ''m sing''\n\
                    # {{Term|botanica|it}} [[vegetale]] [[perenne]]\n#* ''un albero''\n\
                    # [[palo]] che sostiene le [[vele]]\n{{-sill-}}\n# non una definizione\n\
                    == {{-en-}} ==\n{{-noun-|en}}\n# tree\n";
        let entries = parse(text, "albero").entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].senses.len(), 2);
        assert_eq!(
            entries[0].senses[0].definition,
            "(botanica) vegetale perenne"
        );
        assert_eq!(entries[0].senses[0].example.as_deref(), Some("un albero"));
        assert_eq!(entries[0].senses[1].definition, "palo che sostiene le vele");
    }

    #[test]
    fn other_languages_only() {
        assert!(
            parse("== {{-en-}} ==\n{{-noun-|en}}\n# casa\n", "house")
                .entries
                .is_empty()
        );
    }

    #[test]
    fn pronunciation_and_origin() {
        let page = parse(include_str!("../fixtures/it_casa.wikitext"), "casa");
        assert_eq!(page.pronunciation.as_deref(), Some("ˈkasa"));
        let origin = page.etymology.expect("an etymology");
        assert!(
            origin.text.starts_with("dal latino casa, ossia"),
            "{}",
            origin.text
        );
        let first_italic = origin.italic.first().expect("a cited form").clone();
        assert_eq!(&origin.text[first_italic], "casa");
    }
}
