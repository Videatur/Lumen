//! es.wiktionary.org: `== {{lengua|es}} ==`, parts of speech as
//! `==== {{sustantivo femenino|es}} ====`, senses as
//! `;1 {{csem|vivienda}}: …`, examples as `{{ejemplo|…}}` lines below.

use super::{
    Builder, Cleaner, Page, Template, block, capitalize, etymology, heading, ipa, logical_lines,
    lone_template, section, split_once_top_level, templates,
};

pub(super) fn parse(wikitext: &str, page: &str) -> Page {
    let Some(text) = section(
        wikitext,
        |l| {
            heading(l).is_some_and(|(level, h)| level == 2 && h.replace(' ', "") == "{{lengua|es}}")
        },
        |l| heading(l).is_some_and(|(level, _)| level == 2),
    ) else {
        return Page::default();
    };
    let cleaner = Cleaner::new(page, template);
    let mut builder = Builder::default();
    let lines = logical_lines(text);
    for line in &lines {
        if let Some((_, title)) = heading(line) {
            builder.part_of_speech(part_of_speech(title));
            continue;
        }
        if let Some(rest) = line.strip_prefix(';') {
            // `;1 {{csem|x}}: definición`
            let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            let Some((label, definition)) = split_once_top_level(rest, ':') else {
                continue;
            };
            let text = format!("{} {}", cleaner.clean(label), cleaner.clean(definition));
            builder.sense(None, &super::tidy(&text));
        } else if let Some(t) = lone_template(line)
            && t.name == "ejemplo"
            && let Some(example) = cleaner.arg(&t, 0)
        {
            builder.example(&example);
        }
    }
    Page {
        entries: builder.finish(),
        pronunciation: lines.iter().find_map(|line| {
            templates(line)
                .into_iter()
                .find(|t| t.name == "pron-graf")
                .and_then(|t| ipa(t.named("fone")?))
        }),
        etymology: etymology(
            &cleaner,
            &block(
                &lines,
                |l| heading(l).is_some_and(|(_, h)| h.starts_with("Etimología")),
                |l| heading(l).is_some(),
            ),
        ),
    }
}

/// `{{sustantivo femenino|es}}` → "sustantivo femenino"; plain headings
/// ("Etimología 1", "Traducciones") hold no senses, except "Forma verbal"
/// and the like.
fn part_of_speech(title: &str) -> Option<String> {
    if let Some(inner) = title.strip_prefix("{{").and_then(|t| t.strip_suffix("}}")) {
        let t = Template::parse(inner);
        return (t.pos(0) == Some("es")).then(|| t.name.to_owned());
    }
    title.starts_with("Forma ").then(|| title.to_lowercase())
}

fn template(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
    match t.key().as_str() {
        "etim" if matches!(t.pos(0), Some("incierta" | "incierto")) => {
            Some("de origen incierto".into())
        }
        "etimología" | "etim" => {
            let name = language(t.pos(0)?)?;
            let word = c.arg(t, 1).map_or_default(|w| format!(" ''{w}''"));
            let gloss = c.arg(t, 2).map_or_default(|g| format!(" («{g}»)"));
            Some(format!("Del {name}{word}{gloss}"))
        }
        "plm" | "ucf" => c.arg(t, 0).map(|a| capitalize(&a)),
        "csem" | "uso" => c.labels(t, 0),
        "l" | "l+" => c.arg(t, 1),
        "f.v" => c.arg(t, 0).map(|verb| format!("forma de «{verb}»")),
        "variante" | "variante de" => c.arg(t, 0).map(|w| format!("variante de «{w}»")),
        "ejemplo" => c.arg(t, 0),
        _ => None,
    }
}

fn language(code: &str) -> Option<&'static str> {
    Some(match code {
        "la" => "latín",
        "grc" => "griego antiguo",
        "ar" => "árabe",
        "fr" => "francés",
        "en" => "inglés",
        "it" => "italiano",
        "de" => "alemán",
        "pt" => "portugués",
        "gem" => "germánico",
        "got" => "gótico",
        "nah" => "náhuatl",
        "qu" => "quechua",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casa() {
        let entries = parse(include_str!("../fixtures/es_casa.wikitext"), "casa").entries;
        let noun = &entries[0];
        assert_eq!(noun.part_of_speech, "sustantivo femenino");
        assert_eq!(
            noun.senses[0].definition,
            "(vivienda) Edificación destinada a vivienda."
        );
        assert_eq!(noun.senses[1].definition, "Domicilio.");
        assert!(noun.senses.len() >= 10);
        let verb = entries.iter().find(|e| e.part_of_speech == "forma verbal");
        assert_eq!(
            verb.map(|v| v.senses[0].definition.as_str()),
            Some("forma de «casar».")
        );
    }

    #[test]
    fn examples() {
        let text = "== {{lengua|es}} ==\n==== {{verbo intransitivo|es}} ====\n\
                    ;1: Desplazarse rápidamente.\n;2: Apresurarse.\n\
                    {{ejemplo|Corrió a saludar a su madre.|c=libro}}\n\
                    {{ejemplo|Otro.}}\n== {{lengua|gl}} ==\n";
        let entries = parse(text, "correr").entries;
        assert_eq!(entries[0].senses[0].example, None);
        assert_eq!(
            entries[0].senses[1].example.as_deref(),
            Some("Corrió a saludar a su madre.")
        );
    }

    #[test]
    fn pronunciation_and_origin() {
        let page = parse(include_str!("../fixtures/es_casa.wikitext"), "casa");
        assert_eq!(page.pronunciation.as_deref(), None);
        let origin = page.etymology.expect("an etymology");
        assert!(
            origin
                .text
                .starts_with("Del latín casa («choza»), de origen incierto."),
            "{}",
            origin.text
        );
        let first_italic = origin.italic.first().expect("a cited form").clone();
        assert_eq!(&origin.text[first_italic], "casa");
    }
}
