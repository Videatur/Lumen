//! The quicklink rows (see [`crate::quicklinks`]): `google` lists Google,
//! `google gatti neri` searches it.

use super::Provider;
use crate::matcher::{self, Query};
use crate::quicklinks::{self, Link, Quicklinks, ROW_ID, SEARCH_ID};
use crate::{Action, ItemKind, SearchItem, i18n};

/// A search typed after a keyword: the user asked for it by name.
const SEARCH_SCORE: u32 = 950;
/// Listing quicklinks by name needs a prefix match or better (a prefix
/// scores 900 less half the name's length), and two characters: one
/// letter would list half of them under every search.
const MIN_LIST_SCORE: u32 = 800;
const MIN_LIST_CHARS: usize = 2;

/// The quicklinks of the configuration.
#[derive(Debug, Clone)]
pub struct QuicklinksProvider {
    links: Quicklinks,
}

impl QuicklinksProvider {
    pub fn new(links: Quicklinks) -> Self {
        Self { links }
    }
}

impl Provider for QuicklinksProvider {
    fn name(&self) -> &'static str {
        "quicklinks"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        if let Some((link, text)) = self.links.split(query.text)
            && link.takes_query()
            && !text.is_empty()
        {
            out.push(search_row(link, text));
            return;
        }
        if query.text.chars().count() < MIN_LIST_CHARS {
            return;
        }
        for link in self.links.iter() {
            let names =
                std::iter::once(link.name.as_str()).chain(link.keywords.iter().map(String::as_str));
            let Some(score) = matcher::best_score(query, names) else {
                continue;
            };
            if score >= MIN_LIST_SCORE {
                out.push(link_row(link, score));
            }
        }
    }
}

/// The row of a quicklink: <kbd>Enter</kbd> opens it (the site, for one
/// that searches), <kbd>Tab</kbd> turns a searching one into a tag.
pub fn link_row(link: &Link, score: u32) -> SearchItem {
    let t = quicklinks::text();
    let subtitle = if link.takes_query() {
        format!("{} · Tab", i18n::fill(t.search_on, &link.name))
    } else {
        link.url.clone()
    };
    SearchItem {
        id: format!("{ROW_ID}{}", link.id),
        title: link.name.clone(),
        subtitle,
        kind: ItemKind::Quicklink,
        action: Action::OpenUrl(link.url_for("")),
        secondary_action: None,
        score,
    }
}

/// The row that searches `text` with `link` (also the only row while the
/// quicklink is a tag).
pub fn search_row(link: &Link, text: &str) -> SearchItem {
    let t = quicklinks::text();
    let url = link.url_for(text);
    let title = if text.trim().is_empty() {
        i18n::fill(t.search_on, &link.name)
    } else {
        i18n::fill2(t.search_for, text.trim(), &link.name)
    };
    SearchItem {
        id: format!("{SEARCH_ID}{}", link.id),
        title,
        subtitle: url.clone(),
        kind: ItemKind::Quicklink,
        action: Action::OpenUrl(url),
        secondary_action: None,
        score: SEARCH_SCORE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, scoped};
    use crate::quicklinks::QuicklinksConfig;

    fn search(text: &str) -> Vec<SearchItem> {
        let mut out = Vec::new();
        QuicklinksProvider::new(Quicklinks::new(&QuicklinksConfig::default()))
            .search(&Query::parse(text).unwrap(), &mut out);
        out
    }

    #[test]
    fn keyword_and_text_search() {
        let _it = scoped(Lang::It);
        let out = search("yt gatti che suonano");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Cerca «gatti che suonano» su YouTube");
        assert_eq!(
            out[0].action,
            Action::OpenUrl(
                "https://www.youtube.com/results?search_query=gatti%20che%20suonano".into()
            )
        );
    }

    #[test]
    fn names_list_the_quicklink() {
        let _it = scoped(Lang::It);
        let out = search("youtu");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "quicklink:youtube");
        assert_eq!(out[0].subtitle, "Cerca su YouTube · Tab");
        assert_eq!(
            out[0].action,
            Action::OpenUrl("https://www.youtube.com/".into())
        );
        assert!(search("g").is_empty());
        assert!(search("fattura").is_empty());
    }
}
