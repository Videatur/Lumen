//! Pages and settings of the Windows Settings app, found by name and
//! keywords like the Windows search box does.
//!
//! Windows ships the search index of the Settings app as XML
//! (`%WINDIR%\ImmersiveControlPanel\Settings\AllSystemSettings_{GUID}.xml`):
//! one `<SearchableContent>` per page, group or single setting, with
//! indirect strings for its title and keywords and the page it lives on.
//! [`parse`] reads it, the platform layer resolves the strings in the
//! user's language, and [`build`] turns the result into [`SettingEntry`]s
//! that open with an `ms-settings:` URI (see [`page_uri`]). Only the
//! Settings app's own entries are kept: the legacy Control Panel tasks and
//! the Windows Security pages in the same file are skipped.
//!
//! Resolving ~1 700 strings takes seconds, so the entries are cached on
//! disk ([`SettingsCache`]) under a key that changes with the Windows
//! build, the display language and the XML file.

mod pages;
mod parse;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};

use serde::{Deserialize, Serialize};

pub use parse::{RawEntry, parse};

/// Icon font of a glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconFont {
    /// `Segoe Fluent Icons`, installed with Windows 11.
    Fluent,
    /// `Segoe MDL2 Assets`, installed with Windows 10 and 11.
    Mdl2,
    /// `Settings Fluent Icons`, a private font of the Settings app
    /// ([`SETTINGS_ICONS_FONT`]), loaded by the UI.
    Settings,
}

impl IconFont {
    /// The font family name.
    pub const fn family(self) -> &'static str {
        match self {
            Self::Fluent => "Segoe Fluent Icons",
            Self::Mdl2 => "Segoe MDL2 Assets",
            Self::Settings => "Settings Fluent Icons",
        }
    }

    fn from_family(family: &str) -> Option<Self> {
        [Self::Fluent, Self::Mdl2, Self::Settings]
            .into_iter()
            .find(|f| f.family().eq_ignore_ascii_case(family.trim()))
    }
}

/// Where the Settings app keeps [`IconFont::Settings`], below `%WINDIR%`.
pub const SETTINGS_ICONS_FONT: &str = r"SystemResources\Windows.UI.SettingsAppThreshold\SystemSettings\Assets\Fonts\SettingsIcons.ttf";

/// The icon of an entry: one character of an icon font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Glyph {
    #[serde(rename = "c")]
    pub ch: char,
    #[serde(rename = "f")]
    pub font: IconFont,
}

/// A page or setting of the Settings app, ready to search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingEntry {
    /// The stable name of the entry in the index (`AAA_SettingsPageClipboard`).
    #[serde(rename = "i")]
    pub id: String,
    /// "Impostazioni Appunti".
    #[serde(rename = "t")]
    pub title: String,
    /// Lower-case search keywords, in the user's language and in English.
    #[serde(rename = "k", default)]
    pub keywords: Vec<String>,
    /// `ms-settings:clipboard`.
    #[serde(rename = "u")]
    pub uri: String,
    /// Title of the page the setting is on, when it is not a page itself.
    #[serde(rename = "p", default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(rename = "g", default, skip_serializing_if = "Option::is_none")]
    pub glyph: Option<Glyph>,
}

/// The `ms-settings:` URI of a Settings page (`SettingsPageClipboard` →
/// `ms-settings:clipboard`). A page id ending in digits, the newer variant
/// of a page, falls back to the page without them.
pub fn page_uri(page: &str) -> Option<&'static str> {
    let find = |id: &str| {
        pages::PAGES
            .binary_search_by(|(p, _)| (*p).cmp(id))
            .ok()
            .map(|i| pages::PAGES[i].1)
    };
    find(page).or_else(|| {
        let base = page.trim_end_matches(|c: char| c.is_ascii_digit());
        (base.len() < page.len()).then(|| find(base)).flatten()
    })
}

/// What [`build`] could not use.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BuildReport {
    /// Pages without an `ms-settings:` URI, whose entries were dropped.
    pub unmapped_pages: Vec<String>,
    /// Entries whose title did not resolve.
    pub unresolved: usize,
    /// Entries dropped because another one has the same title.
    pub duplicates: usize,
}

/// Turns parsed entries into searchable ones. `resolve` gives the text of
/// an indirect string (`@{windows?ms-resource://…}`), `None` if it has
/// none. Entries on pages without a URI, or without a title, are dropped;
/// of several entries with the same title, the one nearest to its page is
/// kept and gets the keywords of the others.
pub fn build(
    mut raw: Vec<RawEntry>,
    mut resolve: impl FnMut(&str) -> Option<String>,
) -> (Vec<SettingEntry>, BuildReport) {
    let mut report = BuildReport::default();
    // Pages first, so a page keeps its title over its own settings.
    raw.sort_by_key(|e| e.depth);
    let mut page_titles: HashMap<String, String> = HashMap::new();
    let mut by_title: HashMap<String, usize> = HashMap::new();
    let mut entries: Vec<SettingEntry> = Vec::new();
    for entry in raw {
        let Some(uri) = page_uri(&entry.page) else {
            if !report.unmapped_pages.contains(&entry.page) {
                report.unmapped_pages.push(entry.page);
            }
            continue;
        };
        let Some(title) = resolve(&entry.title_ref)
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
        else {
            report.unresolved += 1;
            continue;
        };
        let mut keywords = Vec::new();
        for reference in &entry.keyword_refs {
            if let Some(text) = resolve(reference) {
                add_keywords(&mut keywords, &text);
            }
        }
        let page = if entry.depth == 0 {
            page_titles
                .entry(entry.page.clone())
                .or_insert_with(|| title.clone());
            None
        } else {
            page_titles
                .get(&entry.page)
                .filter(|p| **p != title)
                .cloned()
        };
        let key = title.to_lowercase();
        if let Some(&kept) = by_title.get(&key) {
            report.duplicates += 1;
            let kept: &mut SettingEntry = &mut entries[kept];
            for keyword in keywords {
                if !kept.keywords.contains(&keyword) {
                    kept.keywords.push(keyword);
                }
            }
            continue;
        }
        by_title.insert(key, entries.len());
        entries.push(SettingEntry {
            id: entry.id,
            title,
            keywords,
            uri: uri.to_owned(),
            page,
            glyph: entry.glyph,
        });
    }
    report.unmapped_pages.sort_unstable();
    (entries, report)
}

/// Adds the `;`-separated keywords of `text`, lower-case, without repeats.
fn add_keywords(keywords: &mut Vec<String>, text: &str) {
    for keyword in text.split(';') {
        let keyword = keyword.trim().to_lowercase();
        if !keyword.is_empty() && !keywords.contains(&keyword) {
            keywords.push(keyword);
        }
    }
}

/// The resolved entries on disk, valid while [`Self::key`] matches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsCache {
    /// Windows build, display language and XML file the entries come from.
    pub key: String,
    pub entries: Vec<SettingEntry>,
}

impl SettingsCache {
    /// Bumped when [`SettingEntry`] or the way it is built changes.
    pub const FORMAT: u32 = 1;

    /// The entries in `path` if they were built under `key`.
    pub fn load(path: &Path, key: &str) -> Option<Vec<SettingEntry>> {
        let bytes = std::fs::read(path).ok()?;
        let cache: Self = serde_json::from_slice(&bytes)
            .inspect_err(|err| log::warn!("settings cache {}: {err}", path.display()))
            .ok()?;
        (cache.key == key).then_some(cache.entries)
    }

    /// Caches `entries` in `path`, valid for the Windows build `key`.
    pub fn save(path: &Path, key: &str, entries: &[SettingEntry]) -> crate::Result<()> {
        #[derive(Serialize)]
        struct Borrowed<'a> {
            key: &'a str,
            entries: &'a [SettingEntry],
        }
        use crate::Error;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let json = serde_json::to_vec(&Borrowed { key, entries })
            .expect("settings entries always serialize");
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
    }
}

/// An entry prepared for matching.
#[derive(Debug)]
struct Prepared {
    entry: SettingEntry,
    /// Lower-case title, then each keyword, separated by `\n`: one string
    /// to scan, and no allocation per keystroke.
    text: Box<str>,
    title_len: usize,
}

impl Prepared {
    fn new(entry: SettingEntry) -> Self {
        let mut text = entry.title.to_lowercase();
        let title_len = text.len();
        for keyword in &entry.keywords {
            text.push('\n');
            text.push_str(&keyword.replace('\n', " "));
        }
        Self {
            entry,
            text: text.into(),
            title_len,
        }
    }
}

/// Shared, swappable list of settings, filled in the background once the
/// platform layer has loaded it; empty until then.
#[derive(Debug, Clone, Default)]
pub struct SettingsIndex(Arc<RwLock<Arc<[Prepared]>>>);

/// How much a keyword match counts compared with the same match on the
/// title.
const KEYWORD_WEIGHT: (u32, u32) = (3, 5);
/// Keyword matches below this name score (a match in the middle of a word,
/// or words scattered over the keyword) are noise.
const MIN_KEYWORD_SCORE: u32 = 700;

impl SettingsIndex {
    /// Replaces the entries, preparing them for matching.
    pub fn replace(&self, entries: Vec<SettingEntry>) {
        let prepared: Arc<[Prepared]> = entries.into_iter().map(Prepared::new).collect();
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = prepared;
    }

    fn snapshot(&self) -> Arc<[Prepared]> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.snapshot().len()
    }

    /// The index is not loaded (or the category is off).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Approximate heap size of the entries, for the log.
    pub fn heap_size(&self) -> usize {
        self.snapshot()
            .iter()
            .map(|p| {
                let e = &p.entry;
                size_of::<Prepared>()
                    + p.text.len()
                    + e.id.len()
                    + e.title.len()
                    + e.uri.len()
                    + e.page.as_ref().map_or(0, String::len)
                    + e.keywords
                        .iter()
                        .map(|k| k.len() + size_of::<String>())
                        .sum::<usize>()
            })
            .sum()
    }

    /// The entry with this [`SettingEntry::id`].
    pub fn get(&self, id: &str) -> Option<SettingEntry> {
        self.snapshot()
            .iter()
            .find(|p| p.entry.id == id)
            .map(|p| p.entry.clone())
    }

    /// The icon of the entry with this [`SettingEntry::id`].
    pub fn glyph(&self, id: &str) -> Option<Glyph> {
        self.snapshot()
            .iter()
            .find(|p| p.entry.id == id)
            .and_then(|p| p.entry.glyph)
    }

    /// Entries matching `query`, with their score: the title's, or a
    /// keyword's at a lower weight.
    pub fn search(&self, query: &crate::matcher::Query<'_>) -> Vec<(SettingEntry, u32)> {
        // One letter matches half the index.
        if query.lower.chars().count() < 2 {
            return Vec::new();
        }
        let mut found = Vec::new();
        for prepared in self.snapshot().iter() {
            if !query
                .terms
                .iter()
                .all(|t| prepared.text.contains(t.as_str()))
            {
                continue;
            }
            let title = &prepared.text[..prepared.title_len];
            let by_title = crate::matcher::score_lower(query, title);
            let by_keyword = prepared.text[prepared.title_len..]
                .split('\n')
                .filter(|k| !k.is_empty())
                .filter_map(|k| crate::matcher::score_lower(query, k))
                .filter(|&s| s >= MIN_KEYWORD_SCORE)
                .max()
                .map(|s| s * KEYWORD_WEIGHT.0 / KEYWORD_WEIGHT.1);
            if let Some(score) = by_title.max(by_keyword) {
                found.push((prepared.entry.clone(), score));
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matcher::Query;

    fn entry(title: &str, keywords: &[&str]) -> SettingEntry {
        SettingEntry {
            id: title.to_owned(),
            title: title.to_owned(),
            keywords: keywords.iter().map(|k| (*k).to_owned()).collect(),
            uri: "ms-settings:x".to_owned(),
            page: None,
            glyph: None,
        }
    }

    fn titles(index: &SettingsIndex, query: &str) -> Vec<String> {
        let mut found = index.search(&Query::parse(query).unwrap());
        found.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
        found.into_iter().map(|(e, _)| e.title).collect()
    }

    #[test]
    fn page_uris() {
        assert_eq!(
            page_uri("SettingsPageClipboard"),
            Some("ms-settings:clipboard")
        );
        assert_eq!(
            page_uri("SettingsPageAppsDefaults"),
            Some("ms-settings:defaultapps")
        );
        assert_eq!(
            page_uri("SettingsPageStartup"),
            Some("ms-settings:startupapps")
        );
        // A newer variant of a page.
        assert_eq!(
            page_uri("SettingsPageStart2"),
            Some("ms-settings:personalization-start")
        );
        assert_eq!(page_uri("SettingsPageNope"), None);
        assert!(pages::PAGES.is_sorted_by_key(|(p, _)| *p));
    }

    #[test]
    fn titles_weigh_more_than_keywords() {
        let index = SettingsIndex::default();
        index.replace(vec![
            entry("App di avvio", &["startup apps", "app avvio"]),
            entry("App predefinite", &["programmi predefiniti"]),
            entry("Impostazioni Appunti", &["clipboard history", "copia"]),
            entry("Bluetooth e dispositivi", &["bluetooth", "mouse"]),
            entry("Mouse", &["puntatore"]),
            entry("Penna", &["applicazione della penna"]),
        ]);
        let app = titles(&index, "app");
        assert_eq!(app[..2], ["App di avvio", "App predefinite"]);
        // A title match, then a keyword match, which weighs less.
        assert_eq!(app[2..], ["Impostazioni Appunti", "Penna"]);
        assert_eq!(titles(&index, "appunti"), ["Impostazioni Appunti"]);
        assert_eq!(titles(&index, "clipboard"), ["Impostazioni Appunti"]);
        assert_eq!(titles(&index, "predefinite"), ["App predefinite"]);
        assert_eq!(
            titles(&index, "mouse"),
            ["Mouse", "Bluetooth e dispositivi"]
        );
        // Keywords match at word starts only, and one letter matches nothing.
        assert!(titles(&index, "istory").is_empty());
        assert!(titles(&index, "a").is_empty());
    }

    #[test]
    fn build_maps_pages_resolves_and_dedups() {
        let raw = parse(parse::tests::SAMPLE).unwrap();
        let (entries, report) = build(raw, |r| {
            let id = r.rsplit('/').nth(1)?;
            let kind = r.rsplit('/').next()?.trim_end_matches('}');
            match (id, kind) {
                ("SettingsPageClipboard", "Description") => Some("Impostazioni Appunti".into()),
                ("SettingsPageClipboard", "HighKeywords") => {
                    Some("clipboard history; Copia ;copia".into())
                }
                ("SettingsGroupClipboardHistory", "Description") => {
                    Some("Cronologia Appunti".into())
                }
                ("SettingsGroupClipboardHistory-2", "Description") => {
                    Some("cronologia appunti".into())
                }
                ("SettingsGroupClipboardHistory-2", "HighKeywords") => Some("win+v".into()),
                ("SettingsPageNowhere", "Description") => Some("Nowhere".into()),
                _ => None,
            }
        });
        assert_eq!(report.unmapped_pages, ["SettingsPageNowhere"]);
        assert_eq!(report.duplicates, 1);
        let titles: Vec<_> = entries.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Impostazioni Appunti", "Cronologia Appunti"]);
        let page = &entries[0];
        assert_eq!(page.uri, "ms-settings:clipboard");
        assert_eq!(page.keywords, ["clipboard history", "copia"]);
        assert_eq!(page.page, None);
        assert_eq!(
            page.glyph,
            Some(Glyph {
                ch: '\u{F0E3}',
                font: IconFont::Fluent
            })
        );
        let group = &entries[1];
        assert_eq!(group.page.as_deref(), Some("Impostazioni Appunti"));
        assert_eq!(group.uri, "ms-settings:clipboard");
        // The keywords of the duplicate were merged.
        assert_eq!(group.keywords, ["win+v"]);
    }

    #[test]
    fn cache_round_trip_and_key() {
        let dir = std::env::temp_dir().join(format!("rl-settings-{}", std::process::id()));
        let path = dir.join("settings_index.json");
        let entries = vec![entry("Mouse", &["puntatore"])];
        SettingsCache::save(&path, "k1", &entries).unwrap();
        assert_eq!(SettingsCache::load(&path, "k1"), Some(entries));
        assert_eq!(SettingsCache::load(&path, "k2"), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
