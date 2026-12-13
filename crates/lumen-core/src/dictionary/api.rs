//! Wiktionary requests and answers.
//!
//! The page's wikitext comes from the `MediaWiki` Action API of the
//! edition in the active language
//! (<https://www.mediawiki.org/wiki/API:Parsing_wikitext>); the fallback is
//! the definition endpoint of the English Wiktionary's REST API, which
//! already splits the senses of every language (in English).

use std::collections::HashMap;

use serde::Deserialize;

use super::parse::{Entry, Sense, html_to_text};
use crate::error::{Error, Result};
use crate::util::percent_encode;

/// Wikitext of `page` on the Wiktionary in `lang` (`it`, `en`…), following
/// redirects.
pub(super) fn page_url(lang: &str, page: &str) -> String {
    format!(
        "https://{lang}.wiktionary.org/w/api.php?action=parse&format=json&formatversion=2\
         &redirects=1&prop=wikitext&page={}",
        percent_encode(page)
    )
}

/// Definitions of `term` in every language, from the English Wiktionary.
pub(super) fn definition_url(term: &str) -> String {
    format!(
        "https://en.wiktionary.org/api/rest_v1/page/definition/{}",
        percent_encode(&term.replace(' ', "_"))
    )
}

/// The page of `title` on the Wiktionary in `lang`, opened in the browser.
pub fn article_url(lang: &str, title: &str) -> String {
    format!(
        "https://{lang}.wiktionary.org/wiki/{}",
        percent_encode(&title.replace(' ', "_"))
    )
}

fn invalid(what: impl std::fmt::Display) -> Error {
    Error::Platform(format!("unexpected Wiktionary data: {what}"))
}

#[derive(Deserialize)]
struct ParseAnswer {
    parse: Option<Parsed>,
    error: Option<ApiError>,
}

#[derive(Deserialize)]
struct Parsed {
    title: String,
    wikitext: String,
}

#[derive(Deserialize)]
struct ApiError {
    code: String,
    #[serde(default)]
    info: String,
}

/// The title (after redirects) and wikitext of a page; `None` when there
/// is no such page.
pub(super) fn parse_page(body: &[u8]) -> Result<Option<(String, String)>> {
    let answer: ParseAnswer = serde_json::from_slice(body).map_err(invalid)?;
    match (answer.parse, answer.error) {
        (Some(page), _) => Ok(Some((page.title, page.wikitext))),
        (None, Some(error)) if matches!(error.code.as_str(), "missingtitle" | "invalidtitle") => {
            Ok(None)
        }
        (None, Some(error)) => Err(invalid(format!("{} ({})", error.code, error.info))),
        (None, None) => Err(invalid("no page")),
    }
}

#[derive(Deserialize)]
struct RestEntry {
    #[serde(rename = "partOfSpeech", default)]
    part_of_speech: String,
    #[serde(default)]
    definitions: Vec<RestDefinition>,
}

#[derive(Deserialize)]
struct RestDefinition {
    #[serde(default)]
    definition: String,
    #[serde(default)]
    examples: Vec<String>,
}

/// The entries of the word in the language `lang` (a Wiktionary code such
/// as `sv`), else in English; empty when it has neither.
pub(super) fn parse_definitions(body: &[u8], lang: &str) -> Result<Vec<Entry>> {
    let mut by_language: HashMap<String, Vec<RestEntry>> =
        serde_json::from_slice(body).map_err(invalid)?;
    let entries = by_language
        .remove(lang)
        .or_else(|| by_language.remove("en"))
        .unwrap_or_default();
    Ok(entries
        .into_iter()
        .map(|entry| Entry {
            part_of_speech: entry.part_of_speech,
            senses: entry
                .definitions
                .into_iter()
                .filter_map(|d| {
                    let definition = html_to_text(&d.definition);
                    (!definition.is_empty()).then(|| Sense {
                        definition,
                        example: d
                            .examples
                            .iter()
                            .map(|e| html_to_text(e))
                            .find(|e| !e.is_empty()),
                    })
                })
                .collect(),
        })
        .filter(|e: &Entry| !e.senses.is_empty())
        .collect())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            page_url("it", "casa"),
            "https://it.wiktionary.org/w/api.php?action=parse&format=json&formatversion=2\
             &redirects=1&prop=wikitext&page=casa"
        );
        assert_eq!(
            definition_url("ice cream"),
            "https://en.wiktionary.org/api/rest_v1/page/definition/ice_cream"
        );
        assert_eq!(
            article_url("it", "messa in piega"),
            "https://it.wiktionary.org/wiki/messa_in_piega"
        );
        assert_eq!(
            article_url("de", "Bär"),
            "https://de.wiktionary.org/wiki/B%C3%A4r"
        );
    }

    #[test]
    fn pages() {
        let page = br#"{"parse":{"title":"casa","pageid":1,"wikitext":"== {{-it-}} =="}}"#;
        assert_eq!(
            parse_page(page).unwrap(),
            Some(("casa".to_owned(), "== {{-it-}} ==".to_owned()))
        );
        let missing =
            br#"{"error":{"code":"missingtitle","info":"The page you specified doesn't exist."}}"#;
        assert_eq!(parse_page(missing).unwrap(), None);
        assert!(parse_page(br#"{"error":{"code":"ratelimited"}}"#).is_err());
        assert!(parse_page(b"<html>").is_err());
    }

    pub const DEFINITIONS: &str = r#"{
        "en":[{"partOfSpeech":"Noun","language":"English","definitions":[
            {"definition":"A <a href=\"/wiki/structure\">structure</a> built as an <a href=\"/wiki/abode\">abode</a>.",
             "examples":["This is my <b>house</b>."]},
            {"definition":"<span class=\"x\"></span>"}]}],
        "sv":[{"partOfSpeech":"Noun","language":"Swedish","definitions":[
            {"definition":"<a href=\"/wiki/house\">house</a>"}]}]}"#;

    #[test]
    fn definitions() {
        let english = parse_definitions(DEFINITIONS.as_bytes(), "it").unwrap();
        assert_eq!(english.len(), 1);
        assert_eq!(english[0].part_of_speech, "Noun");
        assert_eq!(english[0].senses.len(), 1);
        assert_eq!(
            english[0].senses[0].definition,
            "A structure built as an abode."
        );
        assert_eq!(
            english[0].senses[0].example.as_deref(),
            Some("This is my house.")
        );
        let swedish = parse_definitions(DEFINITIONS.as_bytes(), "sv").unwrap();
        assert_eq!(swedish[0].senses[0].definition, "house");
        assert!(parse_definitions(br#"{"fr":[]}"#, "it").unwrap().is_empty());
    }
}
