//! URLs and absolute paths typed literally.

use std::path::Path;

use super::Provider;
use crate::matcher::Query;
use crate::util::{as_url, is_remote_path};
use crate::{Action, ItemKind, SearchItem, i18n};

/// Just below the inline answers (calculator, weather): a literal URL or
/// path is almost always what the user wants to open.
const DIRECT_SCORE: u32 = 9_000;

/// Opens what the user typed literally: a URL or an existing absolute path
/// (`C:\Windows`). Environment variables such as `%USERPROFILE%` are not
/// expanded.
#[derive(Debug, Default, Clone, Copy)]
pub struct DirectProvider;

impl Provider for DirectProvider {
    fn name(&self) -> &'static str {
        "direct"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        if let Some(url) = as_url(query.text) {
            out.push(SearchItem {
                id: format!("url:{url}"),
                title: url.clone(),
                subtitle: i18n::t().open_address.to_owned(),
                kind: ItemKind::Web,
                action: Action::OpenUrl(url),
                secondary_action: None,
                score: DIRECT_SCORE,
            });
            return;
        }

        let path = Path::new(query.text);
        if is_remote_path(query.text) {
            // Offered without checking it exists: reading a network path
            // would already send the user's credentials to its server.
            out.push(SearchItem {
                id: format!("path:{}", path.display()),
                title: path.display().to_string(),
                subtitle: i18n::t().open_folder.to_owned(),
                kind: ItemKind::Folder,
                action: Action::OpenPath(path.to_owned()),
                secondary_action: None,
                score: DIRECT_SCORE,
            });
            return;
        }
        if path.is_absolute() && path.exists() {
            let is_dir = path.is_dir();
            out.push(SearchItem {
                id: format!("path:{}", path.display()),
                title: path.display().to_string(),
                subtitle: if is_dir {
                    i18n::t().open_folder
                } else {
                    i18n::t().open_file
                }
                .to_owned(),
                kind: if is_dir {
                    ItemKind::Folder
                } else {
                    ItemKind::File
                },
                action: Action::OpenPath(path.to_owned()),
                secondary_action: Some(Action::RevealPath(path.to_owned())),
                score: DIRECT_SCORE,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_paths_are_offered_without_being_read() {
        let mut out = Vec::new();
        let text = r"\\192.0.2.1\share";
        DirectProvider.search(&Query::parse(text).unwrap(), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, ItemKind::Folder);
        assert!(out[0].icon_source().is_none());
        assert!(out[0].preview_path().is_none());
        assert!(out[0].preview_source().is_none());
    }

    #[test]
    fn opens_existing_paths_and_urls() {
        let mut out = Vec::new();
        let tmp = std::env::temp_dir();
        let text = tmp.display().to_string();
        DirectProvider.search(&Query::parse(&text).unwrap(), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, ItemKind::Folder);

        out.clear();
        DirectProvider.search(&Query::parse("https://gpui.rs").unwrap(), &mut out);
        assert_eq!(out[0].action, Action::OpenUrl("https://gpui.rs".into()));

        out.clear();
        DirectProvider.search(&Query::parse("notepad").unwrap(), &mut out);
        assert!(out.is_empty());
    }
}
