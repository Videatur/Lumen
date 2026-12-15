//! Snippets: named pieces of text or code, saved by the user and copied
//! to the clipboard by searching their name.
//!
//! They live in `snippets.json` next to `config.toml`. The store is shared
//! between the search provider and the snippet views of the launcher; the
//! provider answers from a snapshot while the views replace it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::i18n;

/// A saved snippet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    /// What the snippet is found by. Unique, ignoring case.
    pub name: String,
    /// The text copied to the clipboard.
    pub code: String,
}

impl Snippet {
    /// Stable result id, also used for frecency.
    pub fn id(&self) -> String {
        format!("snippet:{}", self.name.to_lowercase())
    }

    /// The first non-blank line of the code, shown under the name.
    pub fn first_line(&self) -> &str {
        self.code
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("")
    }
}

/// Why a snippet cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    EmptyName,
    EmptyCode,
    DuplicateName,
}

impl Invalid {
    /// Explanation in the active language.
    pub fn message(self) -> &'static str {
        let s = &i18n::t().snippets;
        match self {
            Self::EmptyName => s.empty_name,
            Self::EmptyCode => s.empty_code,
            Self::DuplicateName => s.duplicate_name,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    snippets: Vec<Snippet>,
}

/// Shared, swappable list of snippets, sorted by name.
#[derive(Debug, Clone, Default)]
pub struct SnippetStore(Arc<RwLock<Arc<[Snippet]>>>);

impl SnippetStore {
    /// Loads the snippets, starting empty if the file is missing or corrupt.
    pub fn load(path: &Path) -> Self {
        let file = match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                log::warn!("ignoring corrupt snippets file {}: {err}", path.display());
                File::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => File::default(),
            Err(err) => {
                log::warn!("cannot read snippets file {}: {err}", path.display());
                File::default()
            }
        };
        let store = Self::default();
        store.replace(file.snippets);
        store
    }

    /// Writes atomically: to a temporary file first, then renamed over.
    pub fn save(snippets: &[Snippet], path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let file = File {
            snippets: snippets.to_vec(),
        };
        let json = serde_json::to_string_pretty(&file).expect("snippets always serialize");
        let tmp: PathBuf = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
    }

    /// The snippets as they are now; later changes do not affect it.
    pub fn snapshot(&self) -> Arc<[Snippet]> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The snippets whose name matches `query`, or whose code holds all
    /// its words (ignoring case), by name; all of them for an empty query.
    pub fn matching(&self, query: &str) -> Vec<Snippet> {
        let parsed = crate::matcher::Query::parse(query);
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.snapshot()
            .iter()
            .filter(|s| {
                parsed.as_ref().is_none_or(|q| {
                    crate::matcher::score(q, &s.name).is_some() || {
                        let code = s.code.to_lowercase();
                        words.iter().all(|w| code.contains(w.as_str()))
                    }
                })
            })
            .cloned()
            .collect()
    }

    /// Number of snippets.
    pub fn len(&self) -> usize {
        self.snapshot().len()
    }

    /// There are no snippets.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The snippet called `name` (compared as names are when saving).
    pub fn get(&self, name: &str) -> Option<Snippet> {
        self.snapshot()
            .iter()
            .find(|s| same_name(&s.name, name))
            .cloned()
    }

    fn replace(&self, mut snippets: Vec<Snippet>) {
        snippets.sort_by_key(|s| s.name.to_lowercase());
        snippets.dedup_by(|a, b| same_name(&a.name, &b.name));
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = snippets.into();
    }

    /// Adds a snippet, or replaces the one named `replacing` (when editing).
    /// The name is trimmed; the code is kept as typed, with Windows line
    /// ends turned into `\n`.
    pub fn upsert(
        &self,
        replacing: Option<&str>,
        name: &str,
        code: &str,
    ) -> std::result::Result<Snippet, Invalid> {
        let name = name.trim();
        let code = code.replace("\r\n", "\n");
        if name.is_empty() {
            return Err(Invalid::EmptyName);
        }
        if code.trim().is_empty() {
            return Err(Invalid::EmptyCode);
        }
        let mut snippets = self.snapshot().to_vec();
        let taken = snippets.iter().any(|s| {
            same_name(&s.name, name) && !replacing.is_some_and(|old| same_name(&s.name, old))
        });
        if taken {
            return Err(Invalid::DuplicateName);
        }
        if let Some(old) = replacing {
            snippets.retain(|s| !same_name(&s.name, old));
        }
        let snippet = Snippet {
            name: name.to_owned(),
            code,
        };
        snippets.push(snippet.clone());
        self.replace(snippets);
        Ok(snippet)
    }

    /// Removes the snippet named `name`; returns whether there was one.
    pub fn remove(&self, name: &str) -> bool {
        let mut snippets = self.snapshot().to_vec();
        let before = snippets.len();
        snippets.retain(|s| !same_name(&s.name, name));
        let removed = snippets.len() != before;
        if removed {
            self.replace(snippets);
        }
        removed
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_edits_and_removes() {
        let store = SnippetStore::default();
        store.upsert(None, " Saluto ", "ciao\r\nmondo").unwrap();
        store.upsert(None, "abc", "x").unwrap();
        assert_eq!(store.len(), 2);
        assert_eq!(store.snapshot()[1].name, "Saluto");
        assert_eq!(store.get("saluto").unwrap().code, "ciao\nmondo");
        assert_eq!(
            store.upsert(None, "SALUTO", "y"),
            Err(Invalid::DuplicateName)
        );
        // Editing may keep the name, change its case or rename.
        store.upsert(Some("Saluto"), "saluto", "hey").unwrap();
        assert_eq!(store.get("Saluto").unwrap().code, "hey");
        assert_eq!(
            store.upsert(Some("abc"), "saluto", "y"),
            Err(Invalid::DuplicateName)
        );
        assert!(store.remove("ABC"));
        assert!(!store.remove("abc"));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn refuses_empty_fields() {
        let store = SnippetStore::default();
        assert_eq!(store.upsert(None, "  ", "x"), Err(Invalid::EmptyName));
        assert_eq!(store.upsert(None, "a", " \n "), Err(Invalid::EmptyCode));
        assert!(store.is_empty());
    }

    #[test]
    fn first_line_skips_blank_lines() {
        let s = Snippet {
            name: "n".into(),
            code: "\n   \n  fn main() {}\nx".into(),
        };
        assert_eq!(s.first_line(), "fn main() {}");
    }

    #[test]
    fn round_trips_through_disk() {
        let dir = std::env::temp_dir().join(format!("lumen-snippets-{}", std::process::id()));
        let path = dir.join("snippets.json");
        let store = SnippetStore::default();
        store.upsert(None, "query", "SELECT *\nFROM t;").unwrap();
        SnippetStore::save(&store.snapshot(), &path).unwrap();
        let loaded = SnippetStore::load(&path);
        assert_eq!(loaded.get("query").unwrap().code, "SELECT *\nFROM t;");
        std::fs::remove_dir_all(dir).unwrap();
        assert!(SnippetStore::load(&path).is_empty());
    }
    #[test]
    fn matching_finds_name_or_code() {
        let store = SnippetStore::default();
        store
            .upsert(None, "Firma", "Cordiali saluti\nMario")
            .unwrap();
        store.upsert(None, "sql", "SELECT * FROM t").unwrap();
        let names = |q: &str| {
            store
                .matching(q)
                .into_iter()
                .map(|s| s.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(""), ["Firma", "sql"]);
        assert_eq!(names("fir"), ["Firma"]);
        assert_eq!(names("select from"), ["sql"]);
        assert!(names("nulla").is_empty());
    }
}
