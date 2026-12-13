//! Installed applications (Win32 and Store/MSIX), matched by name or acronym.

use std::sync::{Arc, PoisonError, RwLock};

use super::Provider;
use crate::matcher::{self, Query};
use crate::platform::AppEntry;
use crate::{Action, ItemKind, SearchItem, i18n};

/// Shared, swappable list of installed applications. The platform layer
/// refreshes it in the background while the provider keeps answering from
/// the previous snapshot.
#[derive(Debug, Clone, Default)]
pub struct AppIndex(Arc<RwLock<Arc<[AppEntry]>>>);

impl AppIndex {
    /// Replaces the list, sorted by name and without duplicates.
    pub fn replace(&self, mut apps: Vec<AppEntry>) {
        apps.sort_by_key(|a| a.name.to_lowercase());
        apps.dedup_by(|a, b| a.launch_id == b.launch_id);
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = apps.into();
    }

    /// The applications as they are now; later refreshes do not affect it.
    pub fn snapshot(&self) -> Arc<[AppEntry]> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Number of applications.
    pub fn len(&self) -> usize {
        self.snapshot().len()
    }

    /// No application was found yet.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Installed applications, matched by name, words or acronym.
#[derive(Debug, Clone)]
pub struct AppsProvider {
    index: AppIndex,
}

impl AppsProvider {
    /// A provider searching `index`.
    pub fn new(index: AppIndex) -> Self {
        Self { index }
    }
}

impl Provider for AppsProvider {
    fn name(&self) -> &'static str {
        "apps"
    }

    fn search(&self, query: &Query<'_>, out: &mut Vec<SearchItem>) {
        for app in self.index.snapshot().iter() {
            let Some(score) = matcher::score(query, &app.name) else {
                continue;
            };
            out.push(SearchItem {
                id: format!("app:{}", app.launch_id),
                title: app.name.clone(),
                subtitle: app.path.as_ref().map_or_else(
                    || i18n::t().application.to_owned(),
                    |p| p.display().to_string(),
                ),
                kind: ItemKind::Application,
                action: Action::LaunchApp {
                    launch_id: app.launch_id.clone(),
                },
                secondary_action: app.path.clone().map(Action::RevealPath),
                score,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> AppEntry {
        AppEntry {
            name: name.to_owned(),
            launch_id: name.to_lowercase(),
            path: None,
        }
    }

    #[test]
    fn finds_and_dedups() {
        let index = AppIndex::default();
        index.replace(vec![app("Notepad"), app("Paint"), app("Notepad")]);
        assert_eq!(index.len(), 2);

        let provider = AppsProvider::new(index);
        let mut out = Vec::new();
        provider.search(&Query::parse("note").unwrap(), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].title, "Notepad");
        assert_eq!(out[0].id, "app:notepad");
    }
}
