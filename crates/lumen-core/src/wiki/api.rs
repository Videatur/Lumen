//! Wikipedia requests and answers, through the `MediaWiki` Action API
//! (stable, unlike the `rest_v1` endpoints being retired):
//! <https://www.mediawiki.org/wiki/API:Query>.
//!
//! One request finds the article with the site's own search (so typos and
//! redirects work) and returns its title, short description, introduction
//! and thumbnail.

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::util::percent_encode;

/// Search hits considered: the first one that is not a disambiguation page
/// wins.
const HITS: usize = 3;
/// Sentences of the introduction kept.
const SENTENCES: usize = 6;
/// Width of the thumbnail asked for, in pixels (Wikimedia rounds it to one
/// of its standard sizes).
const THUMBNAIL_WIDTH: u32 = 330;

/// The search URL of `topic` on the Wikipedia in `lang` (`it`, `en`…).
pub(super) fn search_url(lang: &str, topic: &str) -> String {
    format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&format=json&formatversion=2\
         &redirects=1&generator=search&gsrnamespace=0&gsrlimit={HITS}&gsrsearch={}\
         &prop=extracts%7Cpageimages%7Cdescription%7Cpageprops%7Cinfo\
         &exintro=1&explaintext=1&exsentences={SENTENCES}&exlimit={HITS}\
         &piprop=thumbnail&pithumbsize={THUMBNAIL_WIDTH}&pilimit={HITS}\
         &ppprop=disambiguation%7Cwikibase_item&inprop=url",
        percent_encode(topic)
    )
}

fn invalid(what: impl std::fmt::Display) -> Error {
    Error::Platform(format!("unexpected Wikipedia data: {what}"))
}

/// The best article of a search answer.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Found {
    pub title: String,
    pub description: Option<String>,
    pub extract: String,
    pub url: String,
    pub thumbnail: Option<Thumb>,
    /// Its Wikidata item (`Q172610`).
    pub item: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct Thumb {
    pub source: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Deserialize)]
struct Answer {
    query: Option<QueryPart>,
}

#[derive(Deserialize)]
struct QueryPart {
    #[serde(default)]
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    title: String,
    /// Rank in the search results, from 1.
    index: Option<u32>,
    extract: Option<String>,
    description: Option<String>,
    thumbnail: Option<Thumb>,
    pageprops: Option<PageProps>,
    fullurl: Option<String>,
}

#[derive(Deserialize)]
struct PageProps {
    disambiguation: Option<serde_json::Value>,
    wikibase_item: Option<String>,
}

/// The best-ranked real article, or `None` when nothing was found.
pub(super) fn parse_search(body: &[u8]) -> Result<Option<Found>> {
    let answer: Answer = serde_json::from_slice(body).map_err(invalid)?;
    let mut pages = answer.query.map_or_else(Vec::new, |q| q.pages);
    pages.sort_by_key(|p| p.index.unwrap_or(u32::MAX));
    Ok(pages.into_iter().find_map(|page| {
        let disambiguation = page
            .pageprops
            .as_ref()
            .is_some_and(|p| p.disambiguation.is_some());
        let extract = clean(page.extract.as_deref().unwrap_or_default());
        if disambiguation || extract.is_empty() {
            return None;
        }
        Some(Found {
            url: page.fullurl.unwrap_or_else(|| article_url(&page.title)),
            title: page.title,
            description: page
                .description
                .map(|d| d.trim().to_owned())
                .filter(|d| !d.is_empty()),
            extract,
            thumbnail: page.thumbnail,
            item: page.pageprops.and_then(|p| p.wikibase_item),
        })
    }))
}

/// One paragraph without the blank lines and empty brackets left by the
/// removed markup (`Dante ( ; Firenze, 1265)`).
fn clean(extract: &str) -> String {
    let joined = extract
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    joined
        .replace("( ; ", "(")
        .replace("(; ", "(")
        .replace(" ()", "")
        .replace("()", "")
}

fn article_url(title: &str) -> String {
    format!(
        "https://wikipedia.org/wiki/{}",
        percent_encode(&title.replace(' ', "_"))
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub const SEARCH: &str = r#"{"batchcomplete":true,"query":{"pages":[
        {"pageid":1,"ns":0,"title":"Veyron (disambigua)","index":2,
         "extract":"Veyron può riferirsi a:","pageprops":{"disambiguation":""},
         "fullurl":"https://it.wikipedia.org/wiki/Veyron_(disambigua)"},
        {"pageid":516549,"ns":0,"title":"Bugatti Veyron","index":1,
         "extract":"La Bugatti Veyron EB 16.4 è un'automobile sportiva.\n\nProdotta dal 2005.",
         "thumbnail":{"source":"https://thumb.wikimedia.org/veyron.jpg","width":330,"height":212},
         "description":"autovettura del 2005 prodotta dalla Bugatti",
         "pageprops":{"wikibase_item":"Q172610"},
         "fullurl":"https://it.wikipedia.org/wiki/Bugatti_Veyron"}]}}"#;

    #[test]
    fn url() {
        let url = search_url("it", "Bugatti Veyron");
        assert!(url.starts_with("https://it.wikipedia.org/w/api.php?"));
        assert!(url.contains("gsrsearch=Bugatti%20Veyron&"));
    }

    #[test]
    fn picks_the_best_article() {
        let found = parse_search(SEARCH.as_bytes()).unwrap().unwrap();
        assert_eq!(found.title, "Bugatti Veyron");
        assert_eq!(
            found.extract,
            "La Bugatti Veyron EB 16.4 è un'automobile sportiva. Prodotta dal 2005."
        );
        assert_eq!(
            found.description.as_deref(),
            Some("autovettura del 2005 prodotta dalla Bugatti")
        );
        assert_eq!(found.thumbnail.unwrap().width, 330);
        assert_eq!(found.item.as_deref(), Some("Q172610"));
    }

    #[test]
    fn skips_disambiguation_pages() {
        let only = r#"{"query":{"pages":[{"title":"Veyron","index":1,"extract":"Veyron può riferirsi a:","pageprops":{"disambiguation":""}}]}}"#;
        assert_eq!(parse_search(only.as_bytes()).unwrap(), None);
        assert_eq!(parse_search(br#"{"batchcomplete":true}"#).unwrap(), None);
        assert!(parse_search(b"<html>").is_err());
    }

    #[test]
    fn cleans_extracts() {
        assert_eq!(
            clean("Dante Alighieri ( ; Firenze, 1265)\n\nfu un poeta."),
            "Dante Alighieri (Firenze, 1265) fu un poeta."
        );
    }
}
