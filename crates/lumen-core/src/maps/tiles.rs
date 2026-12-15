//! The map of the place panel, made of Geoapify's raster tiles (data ©
//! `OpenStreetMap` contributors): which tiles cover a view centred on a
//! place, at which zoom, and a cache of them on disk
//! (`%LOCALAPPDATA%\Lumen\tiles`), kept for 30 days and at most ~50 MB.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use super::{Category, Place};
use crate::error::{Error, Result};
use crate::platform::HttpClient;
use crate::util::percent_encode;

/// Edge of a tile in logical pixels (the `@2x` image has twice as many).
pub const TILE_SIZE: f64 = 256.0;
/// Closest and farthest zoom used.
const MAX_ZOOM: u8 = 16;
const MIN_ZOOM: u8 = 2;
/// Mercator stops here.
const MAX_LATITUDE: f64 = 85.051_128_78;
/// Tiles older than this are downloaded again (and pruned).
const MAX_TILE_AGE: Duration = Duration::from_hours(30 * 24);
/// The cache is pruned down to `PRUNE_TO` once above `MAX_CACHE_BYTES`.
const MAX_CACHE_BYTES: u64 = 50 * 1024 * 1024;
const PRUNE_TO: u64 = 40 * 1024 * 1024;

/// The map's look, following the window's palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    Light,
    Dark,
}

impl Style {
    /// Geoapify's name of the style.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Light => "osm-bright",
            Self::Dark => "dark-matter",
        }
    }
}

/// A tile of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tile {
    pub zoom: u8,
    pub x: u32,
    pub y: u32,
}

/// A tile and where its top-left corner goes, in logical pixels from the
/// top-left corner of the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub tile: Tile,
    pub left: f64,
    pub top: f64,
}

/// A point in the whole world's pixels at `zoom` (Web Mercator).
fn world_pixel(lat: f64, lon: f64, zoom: u8) -> (f64, f64) {
    let size = TILE_SIZE * f64::from(1u32 << zoom);
    let lat = lat.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians();
    let x = (lon + 180.0) / 360.0 * size;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / PI) / 2.0 * size;
    (x, y)
}

/// The zoom that shows `place` whole in a view of `width` × `height`
/// logical pixels: its area when it has one, otherwise a street's view.
pub fn zoom_for(place: &Place, width: f64, height: f64) -> u8 {
    let default = match place.category {
        Category::Country => 5,
        Category::Region => 7,
        Category::Province => 9,
        Category::City => 12,
        Category::Postcode | Category::District => 14,
        _ => MAX_ZOOM,
    };
    let Some(bbox) = place.bbox else {
        return default;
    };
    // Pixels the area takes at zoom 0.
    let (west, north) = world_pixel(bbox.north, bbox.west, 0);
    let (east, south) = world_pixel(bbox.south, bbox.east, 0);
    let (dx, dy) = ((east - west).abs(), (south - north).abs());
    // Some room around it.
    let fit = |extent: f64, room: f64| {
        if extent <= f64::EPSILON {
            f64::from(MAX_ZOOM)
        } else {
            (room * 0.85 / extent).log2()
        }
    };
    let zoom = fit(dx, width).min(fit(dy, height)).floor();
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 2..=16 first"
    )]
    let zoom = zoom.clamp(f64::from(MIN_ZOOM), f64::from(MAX_ZOOM)) as u8;
    zoom
}

/// The tiles covering a view of `width` × `height` logical pixels centred
/// on `lat`, `lon` at `zoom`. Rows beyond the poles are left out; columns
/// wrap around the date line.
pub fn view(lat: f64, lon: f64, zoom: u8, width: f64, height: f64) -> Vec<Placement> {
    let (cx, cy) = world_pixel(lat, lon, zoom);
    let (left, top) = (cx - width / 2.0, cy - height / 2.0);
    let count = 1i64 << zoom;
    #[allow(clippy::cast_possible_truncation, reason = "tile indices are small")]
    let first_tile = |at: f64| (at / TILE_SIZE).floor() as i64;
    #[allow(clippy::cast_possible_truncation, reason = "tile indices are small")]
    let last_tile = |at: f64| ((at - 1e-9) / TILE_SIZE).floor() as i64;
    let mut tiles = Vec::new();
    for ty in first_tile(top)..=last_tile(top + height) {
        if !(0..count).contains(&ty) {
            continue;
        }
        for tx in first_tile(left)..=last_tile(left + width) {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "wrapped into 0..2^zoom"
            )]
            tiles.push(Placement {
                tile: Tile {
                    zoom,
                    x: tx.rem_euclid(count) as u32,
                    y: ty as u32,
                },
                left: tx as f64 * TILE_SIZE - left,
                top: ty as f64 * TILE_SIZE - top,
            });
        }
    }
    tiles
}

/// The `@2x` image of `tile`.
pub fn tile_url(style: Style, tile: Tile, key: &str) -> String {
    format!(
        "https://maps.geoapify.com/v1/tile/{}/{}/{}/{}@2x.png?apiKey={}",
        style.name(),
        tile.zoom,
        tile.x,
        tile.y,
        percent_encode(key.trim())
    )
}

/// Downloaded tiles on disk. Cloning is cheap.
#[derive(Debug, Clone)]
pub struct TileCache {
    dir: PathBuf,
    pruned: Arc<AtomicBool>,
}

impl TileCache {
    /// A cache in `dir`, created when the first tile is stored.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            pruned: Arc::new(AtomicBool::new(false)),
        }
    }

    /// `%LOCALAPPDATA%\Lumen\tiles`.
    pub fn default_dir() -> Option<PathBuf> {
        Some(dirs::data_local_dir()?.join("Lumen").join("tiles"))
    }

    fn path(&self, style: Style, tile: Tile) -> PathBuf {
        self.dir
            .join(style.name())
            .join(tile.zoom.to_string())
            .join(tile.x.to_string())
            .join(format!("{}.png", tile.y))
    }

    /// The PNG of `tile`, from the disk or downloaded with `key` (and then
    /// kept). The first call prunes the cache. Blocks: call it on a
    /// background thread.
    pub fn get(
        &self,
        http: &dyn HttpClient,
        style: Style,
        tile: Tile,
        key: &str,
    ) -> Result<Vec<u8>> {
        if !self.pruned.swap(true, Ordering::Relaxed) {
            prune(&self.dir, SystemTime::now());
        }
        let path = self.path(style, tile);
        let fresh = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age < MAX_TILE_AGE);
        if fresh && let Ok(bytes) = std::fs::read(&path) {
            return Ok(bytes);
        }
        let bytes = http.get(&tile_url(style, tile, key))?;
        if !bytes.starts_with(b"\x89PNG") {
            return Err(Error::Platform("a map tile is not a PNG".to_owned()));
        }
        if let Err(err) = write(&path, &bytes) {
            log::debug!("map tile not cached: {err}");
        }
        Ok(bytes)
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or(path);
    std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
    let temporary = path.with_extension("png.tmp");
    std::fs::write(&temporary, bytes).map_err(|e| Error::io(&temporary, e))?;
    std::fs::rename(&temporary, path).map_err(|e| Error::io(path, e))
}

/// Deletes the tiles older than 30 days, then the oldest ones while the
/// cache is above 50 MB.
fn prune(dir: &Path, now: SystemTime) {
    let mut files = Vec::new();
    collect(dir, 0, &mut files);
    let mut total: u64 = 0;
    let mut kept = Vec::new();
    for (path, size, modified) in files {
        let old = now
            .duration_since(modified)
            .is_ok_and(|age| age >= MAX_TILE_AGE);
        if old {
            let _ = std::fs::remove_file(&path);
        } else {
            total += size;
            kept.push((path, size, modified));
        }
    }
    if total <= MAX_CACHE_BYTES {
        return;
    }
    kept.sort_by_key(|(_, _, modified)| *modified);
    for (path, size, _) in kept {
        if total <= PRUNE_TO {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
    log::info!("map tiles pruned to {} KB", total / 1024);
}

/// The files under `dir` (style / zoom / x / y.png), with size and date.
fn collect(dir: &Path, depth: u8, out: &mut Vec<(PathBuf, u64, SystemTime)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() && depth < 4 {
            collect(&entry.path(), depth + 1, out);
        } else if meta.is_file() {
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((entry.path(), meta.len(), modified));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::BBox;

    fn place(category: Category, bbox: Option<BBox>) -> Place {
        Place {
            id: "x".into(),
            name: "x".into(),
            address: String::new(),
            lat: 41.89021,
            lon: 12.492_231,
            category,
            bbox,
        }
    }

    #[test]
    fn tiles_cover_the_view() {
        // The Colosseum at zoom 16: tile 35_042 × 24_354.
        let tiles = view(41.89021, 12.492_231, 16, 431.0, 190.0);
        assert!(
            tiles
                .iter()
                .any(|p| p.tile.x == 35_042 && p.tile.y == 24_354)
        );
        // Every pixel is covered, by 2 to 3 columns and 1 to 2 rows.
        assert!((2..=6).contains(&tiles.len()), "{tiles:?}");
        for p in &tiles {
            assert!(p.left < 431.0 && p.left + TILE_SIZE > 0.0);
            assert!(p.top < 190.0 && p.top + TILE_SIZE > 0.0);
        }
        let min_left = tiles.iter().map(|p| p.left).fold(f64::MAX, f64::min);
        let min_top = tiles.iter().map(|p| p.top).fold(f64::MAX, f64::min);
        assert!(min_left <= 0.0 && min_top <= 0.0);
    }

    #[test]
    fn columns_wrap_around_the_date_line() {
        let tiles = view(0.0, 179.99, 2, 431.0, 190.0);
        let xs: Vec<u32> = tiles.iter().map(|p| p.tile.x).collect();
        assert!(xs.contains(&3) && xs.contains(&0), "{xs:?}");
        // Near the pole, rows above the world are left out.
        let tiles = view(85.0, 0.0, 3, 431.0, 190.0);
        assert!(tiles.iter().all(|p| p.tile.y < 8));
    }

    #[test]
    fn zoom_follows_the_area() {
        assert_eq!(
            zoom_for(&place(Category::Attraction, None), 431.0, 190.0),
            16
        );
        assert_eq!(zoom_for(&place(Category::City, None), 431.0, 190.0), 12);
        // Rome's area: about zoom 9 or 10 in a 431 × 190 view.
        let rome = BBox {
            west: 12.234_464,
            south: 41.655_651,
            east: 12.855_864,
            north: 42.141_078,
        };
        let zoom = zoom_for(&place(Category::City, Some(rome)), 431.0, 190.0);
        assert!((8..=10).contains(&zoom), "{zoom}");
        // Italy's.
        let italy = BBox {
            west: 6.6,
            south: 35.5,
            east: 18.5,
            north: 47.1,
        };
        let zoom = zoom_for(&place(Category::Country, Some(italy)), 431.0, 190.0);
        assert!((3..=5).contains(&zoom), "{zoom}");
        // A building's tiny area: no closer than 16.
        let tiny = BBox {
            west: 12.4908,
            south: 41.8894,
            east: 12.4909,
            north: 41.8895,
        };
        assert_eq!(
            zoom_for(&place(Category::Address, Some(tiny)), 431.0, 190.0),
            16
        );
    }

    #[test]
    fn url() {
        let tile = Tile {
            zoom: 16,
            x: 34_810,
            y: 24_246,
        };
        assert_eq!(
            tile_url(Style::Dark, tile, "k"),
            "https://maps.geoapify.com/v1/tile/dark-matter/16/34810/24246@2x.png?apiKey=k"
        );
    }

    /// Serves a PNG header, counting requests.
    #[derive(Default)]
    struct Fake(std::sync::Mutex<usize>);

    impl HttpClient for Fake {
        fn get(&self, _: &str) -> Result<Vec<u8>> {
            *self.0.lock().unwrap() += 1;
            Ok(b"\x89PNG\r\n\x1a\nfake".to_vec())
        }
    }

    #[test]
    fn disk_cache() {
        let dir = std::env::temp_dir().join(format!("lumen-tiles-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = TileCache::new(&dir);
        let http = Fake::default();
        let tile = Tile {
            zoom: 3,
            x: 4,
            y: 2,
        };
        let first = cache.get(&http, Style::Light, tile, "k").unwrap();
        let second = cache.get(&http, Style::Light, tile, "k").unwrap();
        assert_eq!(first, second);
        assert_eq!(*http.0.lock().unwrap(), 1);
        assert!(
            dir.join("osm-bright")
                .join("3")
                .join("4")
                .join("2.png")
                .is_file()
        );
        // Pruning keeps what is recent and small.
        prune(&dir, SystemTime::now());
        assert!(dir.join("osm-bright/3/4/2.png").is_file());
        // A month later it is gone.
        prune(&dir, SystemTime::now() + MAX_TILE_AGE);
        assert!(!dir.join("osm-bright/3/4/2.png").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
