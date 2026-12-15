//! Application and file icons, loaded off the UI thread and cached, so a
//! result's icon is fetched from the shell once; past a limit the images
//! shown longest ago are dropped.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{App, RenderImage};
use image::{Frame, RgbaImage};
use lumen_core::platform::IconImage;

use crate::state::AppState;

/// Icons kept in memory (about 4 KB each at 100 % scaling).
const CAPACITY: usize = 512;
/// Large preview pictures kept.
const PREVIEW_CAPACITY: usize = 24;
/// Pixels kept by each cache, in bytes: a map or a picture of the
/// clipboard takes megabytes, so counting the images is not enough.
const MAX_BYTES: usize = 12 * 1024 * 1024;

struct Cached {
    /// `None`: the item has no icon of its own and keeps its glyph.
    image: Option<Arc<RenderImage>>,
    bytes: usize,
    /// When it was last shown, on the cache's clock.
    used: Cell<u64>,
}

#[derive(Default)]
pub struct IconCache {
    loaded: HashMap<String, Cached>,
    loading: HashSet<String>,
    capacity: usize,
    clock: Cell<u64>,
}

/// Small list icons and large preview pictures, cached separately.
pub struct Images {
    pub icons: IconCache,
    pub previews: IconCache,
}

impl Default for Images {
    fn default() -> Self {
        Self {
            icons: IconCache::with_capacity(CAPACITY),
            previews: IconCache::with_capacity(PREVIEW_CAPACITY),
        }
    }
}

impl IconCache {
    fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity,
            ..Self::default()
        }
    }

    pub fn get(&self, source: &str) -> Option<Arc<RenderImage>> {
        let cached = self.loaded.get(source)?;
        cached.used.set(self.tick());
        cached.image.clone()
    }

    fn tick(&self) -> u64 {
        let now = self.clock.get() + 1;
        self.clock.set(now);
        now
    }

    /// Stores loaded icons; returns the images evicted to make room: those
    /// shown longest ago, never the ones just loaded.
    fn insert(&mut self, icons: Vec<(String, Option<Arc<RenderImage>>)>) -> Vec<Arc<RenderImage>> {
        let mut evicted = Vec::new();
        let now = self.tick();
        for (source, image) in icons {
            self.loading.remove(&source);
            let bytes = image
                .as_ref()
                .and_then(|image| image.as_bytes(0))
                .map_or(0, <[u8]>::len);
            let cached = Cached {
                image,
                bytes,
                used: Cell::new(now),
            };
            evicted.extend(self.loaded.insert(source, cached).and_then(|old| old.image));
        }
        let mut total: usize = self.loaded.values().map(|cached| cached.bytes).sum();
        while self.loaded.len() > self.capacity || total > MAX_BYTES {
            let oldest = self
                .loaded
                .iter()
                .filter(|(_, cached)| cached.used.get() < now)
                .min_by_key(|(_, cached)| cached.used.get())
                .map(|(source, _)| source.clone());
            let Some(cached) = oldest.and_then(|source| self.loaded.remove(&source)) else {
                break; // only the images just loaded are left
            };
            total -= cached.bytes;
            evicted.extend(cached.image);
        }
        evicted
    }
}

/// Loads the icons in `sources` that are neither cached nor already being
/// loaded, `size` physical pixels wide, then repaints the launcher.
pub fn request(sources: impl IntoIterator<Item = String>, size: u32, cx: &mut App) {
    load(sources, size, false, cx);
}

/// Loads the large preview picture of `source` (a thumbnail when the shell
/// has one), at most `size` physical pixels on each edge.
pub fn request_preview(source: String, size: u32, cx: &mut App) {
    load([source], size, true, cx);
}

fn load(sources: impl IntoIterator<Item = String>, size: u32, preview: bool, cx: &mut App) {
    let state = cx.global_mut::<AppState>();
    let cache = if preview {
        &mut state.images.previews
    } else {
        &mut state.images.icons
    };
    let missing: Vec<String> = sources
        .into_iter()
        .filter(|source| !cache.loaded.contains_key(source) && cache.loading.insert(source.clone()))
        .collect();
    if missing.is_empty() {
        return;
    }
    let loader = state.icon_loader.clone();
    let work = cx.background_executor().spawn(async move {
        missing
            .into_iter()
            .map(|source| {
                let result = if preview {
                    loader.preview(&source, size)
                } else {
                    loader.load(&source, size)
                };
                let image = match result {
                    Ok(icon) => icon.and_then(to_render_image),
                    Err(err) => {
                        log::debug!("no icon for {source}: {err}");
                        None
                    }
                };
                (source, image)
            })
            .collect::<Vec<_>>()
    });
    store(work, preview, cx);
}

/// Decodes a downloaded picture (JPEG, PNG or WebP) into the preview cache
/// under `source`, off the UI thread, unless it is there already.
pub fn request_encoded(source: String, bytes: Arc<[u8]>, cx: &mut App) {
    let cache = &mut cx.global_mut::<AppState>().images.previews;
    if cache.loaded.contains_key(&source) || !cache.loading.insert(source.clone()) {
        return;
    }
    let work = cx.background_executor().spawn(async move {
        let image = decode(&bytes);
        if image.is_none() {
            log::debug!("cannot decode the picture {source}");
        }
        vec![(source, image)]
    });
    store(work, true, cx);
}

/// Loads a picture that `read` returns as PNG (an image of the clipboard
/// history) into the icon or preview cache under `source`, shrunk to fit
/// `size` physical pixels on each edge, off the UI thread.
pub fn request_png(
    source: String,
    size: u32,
    preview: bool,
    read: impl FnOnce() -> Option<Arc<[u8]>> + Send + 'static,
    cx: &mut App,
) {
    let images = &mut cx.global_mut::<AppState>().images;
    let cache = if preview {
        &mut images.previews
    } else {
        &mut images.icons
    };
    if cache.loaded.contains_key(&source) || !cache.loading.insert(source.clone()) {
        return;
    }
    let work = cx.background_executor().spawn(async move {
        let image = read().and_then(|png| decode_fitting(&png, size.max(1)));
        if image.is_none() {
            log::debug!("cannot load the picture {source}");
        }
        vec![(source, image)]
    });
    store(work, preview, cx);
}

/// Stores the picture `make` draws (RGBA, such as the map of a place) in
/// the preview cache under `source`, made off the UI thread, unless it is
/// there already or being made. `None` is cached too: it is not tried
/// again until it makes room for others.
pub fn request_rgba(
    source: String,
    make: impl FnOnce() -> Option<RgbaImage> + Send + 'static,
    cx: &mut App,
) {
    let cache = &mut cx.global_mut::<AppState>().images.previews;
    if cache.loaded.contains_key(&source) || !cache.loading.insert(source.clone()) {
        return;
    }
    let work = cx.background_executor().spawn(async move {
        let image = make().map(|mut image| {
            for pixel in image.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            Arc::new(RenderImage::new([Frame::new(image)]))
        });
        vec![(source, image)]
    });
    store(work, true, cx);
}

/// Whether the preview cache holds (or is making) `source`.
pub fn has_preview(source: &str, cx: &App) -> bool {
    let cache = &cx.global::<AppState>().images.previews;
    cache.loaded.contains_key(source) || cache.loading.contains(source)
}

/// Caches the images `work` loads, then repaints the launcher.
fn store(work: gpui::Task<Vec<(String, Option<Arc<RenderImage>>)>>, preview: bool, cx: &mut App) {
    cx.spawn(async move |cx| {
        let icons = work.await;
        cx.update(|cx| {
            let images = &mut cx.global_mut::<AppState>().images;
            let cache = if preview {
                &mut images.previews
            } else {
                &mut images.icons
            };
            let evicted = cache.insert(icons);
            for image in evicted {
                cx.drop_image(image, None);
            }
            if let Some(window) = cx.global::<AppState>().window {
                let _ = window.update(cx, |_, _, cx| cx.notify());
            }
        });
    })
    .detach();
}

/// The loader already produces BGRA, the layout GPUI uploads as is.
fn to_render_image(icon: IconImage) -> Option<Arc<RenderImage>> {
    let buffer = RgbaImage::from_raw(icon.width, icon.height, icon.bgra)?;
    Some(Arc::new(RenderImage::new([Frame::new(buffer)])))
}

/// GPUI uploads BGRA: the red and blue channels of the decoded RGBA swap.
fn decode(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let mut image = image::load_from_memory(bytes).ok()?.into_rgba8();
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}

/// Like [`decode`], shrunk (keeping its proportions) to fit `size`.
fn decode_fitting(bytes: &[u8], size: u32) -> Option<Arc<RenderImage>> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let decoded = if decoded.width() > size || decoded.height() > size {
        decoded.resize(size, size, image::imageops::FilterType::Triangle)
    } else {
        decoded
    };
    let mut image = decoded.into_rgba8();
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(edge: u32) -> Arc<RenderImage> {
        Arc::new(RenderImage::new([Frame::new(RgbaImage::new(edge, edge))]))
    }

    #[test]
    fn the_icons_shown_longest_ago_make_room() {
        let mut cache = IconCache::with_capacity(2);
        assert!(
            cache
                .insert(vec![("a".into(), Some(picture(1)))])
                .is_empty()
        );
        assert!(cache.insert(vec![("b".into(), None)]).is_empty());
        assert!(cache.get("a").is_some());
        // "b" was used before "a"; it has no image to hand back.
        assert!(
            cache
                .insert(vec![("c".into(), Some(picture(1)))])
                .is_empty()
        );
        assert!(cache.loaded.contains_key("a") && !cache.loaded.contains_key("b"));
        assert_eq!(cache.insert(vec![("d".into(), Some(picture(1)))]).len(), 1);
        assert!(cache.loaded.contains_key("c") && cache.loaded.contains_key("d"));
    }

    #[test]
    fn large_pictures_are_limited_by_size() {
        let mut cache = IconCache::with_capacity(PREVIEW_CAPACITY);
        // 4 MB each: three fit.
        for source in ["a", "b", "c"] {
            assert!(
                cache
                    .insert(vec![(source.into(), Some(picture(1024)))])
                    .is_empty()
            );
        }
        assert_eq!(
            cache.insert(vec![("d".into(), Some(picture(1024)))]).len(),
            1
        );
        assert!(!cache.loaded.contains_key("a"));
        // One larger than the limit is still kept: it is on screen.
        assert_eq!(
            cache.insert(vec![("e".into(), Some(picture(2048)))]).len(),
            3
        );
        assert!(cache.get("e").is_some());
    }
}
