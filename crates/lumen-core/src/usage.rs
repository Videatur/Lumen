//! Frecency: frequently and recently used results float to the top.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

const DAY: u64 = 24 * 60 * 60;
/// Upper bound of the boost, so a very popular item cannot beat a much
/// better textual match.
const MAX_BOOST: u32 = 120;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    count: u32,
    /// Seconds since the Unix epoch.
    last_used: u64,
}

/// How often and how recently each result was opened, by result id.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UsageStore {
    entries: HashMap<String, Entry>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl UsageStore {
    /// Loads the store, starting empty if the file is missing or corrupt.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                log::warn!("ignoring corrupt usage file {}: {err}", path.display());
                Self::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                log::warn!("cannot read usage file {}: {err}", path.display());
                Self::default()
            }
        }
    }

    /// Writes atomically: to a temporary file first, then renamed over.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
        }
        let json = serde_json::to_string(self).expect("usage store always serializes");
        let tmp: PathBuf = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| Error::io(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
    }

    /// Records that the result `id` was opened now.
    pub fn record(&mut self, id: &str) {
        self.record_at(id, now());
    }

    fn record_at(&mut self, id: &str, at: u64) {
        let entry = self.entries.entry(id.to_owned()).or_default();
        entry.count = entry.count.saturating_add(1);
        entry.last_used = at;
    }

    /// The ids starting with `prefix`, most used first (then most recently
    /// used), at most `limit`.
    pub fn top(&self, prefix: &str, limit: usize) -> Vec<&str> {
        let mut found: Vec<(&str, &Entry)> = self
            .entries
            .iter()
            .filter(|(id, _)| id.starts_with(prefix))
            .map(|(id, entry)| (id.as_str(), entry))
            .collect();
        found.sort_unstable_by(|a, b| {
            (b.1.count, b.1.last_used, a.0).cmp(&(a.1.count, a.1.last_used, b.0))
        });
        found.into_iter().take(limit).map(|(id, _)| id).collect()
    }

    /// Score added to the result `id`: higher when used often and recently.
    pub fn boost(&self, id: &str) -> u32 {
        self.boost_at(id, now())
    }

    fn boost_at(&self, id: &str, at: u64) -> u32 {
        let Some(entry) = self.entries.get(id) else {
            return 0;
        };
        let age = at.saturating_sub(entry.last_used);
        let recency = match age {
            a if a < DAY => 4.0,
            a if a < 7 * DAY => 2.0,
            a if a < 30 * DAY => 1.0,
            _ => 0.5,
        };
        let raw = f64::from(entry.count).ln_1p() * 15.0 * recency;
        // `raw` is non-negative and the result is clamped, so the cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let boost = raw.min(f64::from(MAX_BOOST)) as u32;
        boost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_has_no_boost() {
        assert_eq!(UsageStore::default().boost_at("x", 0), 0);
    }

    #[test]
    fn frequent_and_recent_wins() {
        let mut s = UsageStore::default();
        let t = 100 * DAY;
        for _ in 0..5 {
            s.record_at("a", t);
        }
        s.record_at("b", t);
        s.record_at("c", t - 60 * DAY);
        assert!(s.boost_at("a", t) > s.boost_at("b", t));
        assert!(s.boost_at("b", t) > s.boost_at("c", t));
        assert!(s.boost_at("a", t) <= MAX_BOOST);
    }

    #[test]
    fn round_trips_through_disk() {
        let dir = std::env::temp_dir().join(format!("lumen-usage-{}", std::process::id()));
        let path = dir.join("usage.json");
        let mut s = UsageStore::default();
        s.record("app:notepad");
        s.save(&path).unwrap();
        let loaded = UsageStore::load(&path);
        assert!(loaded.boost("app:notepad") > 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
