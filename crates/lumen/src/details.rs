//! File details shown in the preview panel (type, size, dates, version),
//! read off the UI thread and cached, so moving the selection shows them
//! at once: the details of every visible result are read as soon as the
//! results arrive, the selected one first.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::App;
use lumen_core::preview::FileDetails;

use crate::state::AppState;

/// Past this many entries the cache starts over.
const CAPACITY: usize = 1024;

#[derive(Default)]
pub struct DetailsCache {
    loaded: HashMap<PathBuf, Arc<FileDetails>>,
    loading: HashSet<PathBuf>,
}

impl DetailsCache {
    pub fn get(&self, path: &Path) -> Option<Arc<FileDetails>> {
        self.loaded.get(path).cloned()
    }

    /// Forgets everything, so dates and sizes are read again: called when
    /// the launcher opens.
    pub fn clear(&mut self) {
        self.loaded.clear();
    }
}

/// Reads, in order, the details of the `paths` that are neither cached nor
/// already being read, then repaints the launcher.
pub fn request(paths: impl IntoIterator<Item = PathBuf>, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    let cache = &mut state.details;
    let missing: Vec<PathBuf> = paths
        .into_iter()
        .filter(|path| !cache.loaded.contains_key(path) && cache.loading.insert(path.clone()))
        .collect();
    if missing.is_empty() {
        return;
    }
    let inspector = state.inspector.clone();
    cx.spawn(async move |cx| {
        // One at a time, so the selected item (first) is ready first.
        for path in missing {
            let inspector = inspector.clone();
            let lookup = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { inspector.details(&lookup) })
                .await;
            cx.update(|cx| {
                let cache = &mut cx.global_mut::<AppState>().details;
                cache.loading.remove(&path);
                match result {
                    Ok(details) => {
                        if cache.loaded.len() >= CAPACITY {
                            cache.loaded.clear();
                        }
                        cache.loaded.insert(path, Arc::new(details));
                    }
                    Err(err) => log::debug!("no details for {}: {err}", path.display()),
                }
                if let Some(window) = cx.global::<AppState>().window {
                    let _ = window.update(cx, |_, _, cx| cx.notify());
                }
            });
        }
    })
    .detach();
}
