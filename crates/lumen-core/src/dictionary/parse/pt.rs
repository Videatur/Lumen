//! pt.wiktionary.org: `={{-pt-}}=`, parts of speech as `==Substantivo==`,
//! senses as `# …`, examples as `#* ''…''`.

use super::{
    Builder, Cleaner, Page, Template, block, etymology, heading, ipa, list_item, logical_lines,
    section,
};

/// Second-level headings that are not parts of speech.
const OTHER_SECTIONS: &[&str] = &[
    "pronúncia",
    "etimologia",
    "tradução",
    "traduções",
    "ver também",
    "referências",
    "fontes",
    "anagramas",
    "notas",
    "sinônimos",
    "antônimos",
];

pub(super) fn parse(wikitext: &str, page: &str) -> Page {
    let Some(text) = section(
        wikitext,
        |l| heading(l).is_some_and(|(level, h)| level == 1 && h.replace(' ', "") == "{{-pt-}}"),
        |l| heading(l).is_some_and(|(level, _)| level == 1),
    ) else {
        return Page::default();
    };
    let cleaner = Cleaner::new(page, template);
    let mut builder = Builder::default();
    let lines = logical_lines(text);
    for line in &lines {
        if let Some((level, title)) = heading(line) {
            let is_pos = level == 2 && !OTHER_SECTIONS.contains(&title.to_lowercase().as_str());
            builder.part_of_speech(is_pos.then(|| cleaner.clean(title)));
            continue;
        }
        match list_item(line) {
            Some(("#", body)) => builder.sense(None, &cleaner.clean(body)),
            Some(("#*" | "#*:", body)) => builder.example(&cleaner.clean(body)),
            _ => {}
        }
    }
    let pronunciation = block(
        &lines,
        |l| heading(l).is_some_and(|(_, h)| h.to_lowercase().contains("pronúncia")),
        |l| heading(l).is_some_and(|(level, _)| level <= 2),
    )
    .into_iter()
    .filter(|l| l.contains("AFI"))
    .find_map(|l| {
        let start = l.find('/')?;
        let end = start + 1 + l[start + 1..].find('/')?;
        ipa(&l[start..=end])
    });
    Page {
        entries: builder.finish(),
        pronunciation,
        etymology: etymology(
            &cleaner,
            &block(
                &lines,
                |l| heading(l).is_some_and(|(_, h)| h.to_lowercase().contains("etimologia")),
                |l| heading(l).is_some(),
            ),
        ),
    }
}

fn template(t: &Template<'_>, c: &Cleaner<'_>) -> Option<String> {
    match t.key().as_str() {
        "etimo" | "etimo2" => {
            let name = language(t.pos(0)?)?;
            let word = c.arg(t, 1).map_or_default(|w| format!(" ''{w}''"));
            Some(format!("Do {name}{word}"))
        }
        // {{escopo|pt|Botânica}}, {{escopo2|Informal}}
        "escopo" => c.labels(t, 1),
        "escopo2" | "termo" => c.labels(t, 0),
        "l" | "link" | "l.o." => c.arg(t, 1).or_else(|| c.arg(t, 0)),
        "w" => c.arg(t, 1).or_else(|| c.arg(t, 0)),
        _ => None,
    }
}

fn language(code: &str) -> Option<&'static str> {
    Some(match code {
        "la" => "latim",
        "grc" => "grego antigo",
        "ar" => "árabe",
        "fr" => "francês",
        "en" => "inglês",
        "it" => "italiano",
        "es" => "espanhol",
        "de" => "alemão",
        "tpn" | "tupi" => "tupi",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casa() {
        let entries = parse(include_str!("../fixtures/pt_casa.wikitext"), "casa").entries;
        let noun = &entries[0];
        assert_eq!(noun.part_of_speech, "Substantivo");
        assert_eq!(noun.senses[0].definition, "construção que serve de moradia");
        assert_eq!(
            noun.senses[0].example.as_deref(),
            Some("Sua casa é muito bonita!")
        );
        assert_eq!(noun.senses[1].definition, "domicílio, residência");
        let verb = &entries[1];
        assert_eq!(verb.part_of_speech, "Forma verbal");
        assert!(verb.senses[0].definition.ends_with("do verbo casar"));
    }

    #[test]
    fn pronunciation_and_origin() {
        let page = parse(include_str!("../fixtures/pt_casa.wikitext"), "casa");
        assert_eq!(page.pronunciation.as_deref(), Some("ˈka.zɐ"));
        let origin = page.etymology.expect("an etymology");
        assert!(
            origin.text.starts_with("Do latim casa, possivelmente"),
            "{}",
            origin.text
        );
        let first_italic = origin.italic.first().expect("a cited form").clone();
        assert_eq!(&origin.text[first_italic], "casa");
    }
}
