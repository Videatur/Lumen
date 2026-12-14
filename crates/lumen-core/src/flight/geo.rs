//! Great circles (the route drawn on the map, distances) and the embedded
//! world map.

use std::sync::LazyLock;

const EARTH_RADIUS_KM: f64 = 6371.0;

/// A point on the Earth, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    /// A point at latitude `lat` and longitude `lon`, in degrees.
    pub const fn new(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }
}

/// Great-circle distance in kilometres.
pub fn distance_km(a: LatLon, b: LatLon) -> f64 {
    let (la1, la2) = (a.lat.to_radians(), b.lat.to_radians());
    let dlat = la2 - la1;
    let dlon = (b.lon - a.lon).to_radians();
    let h = (dlat / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * h.sqrt().min(1.0).asin()
}

/// `steps + 1` points along the great circle from `a` to `b`. Longitudes
/// are continuous (they may leave -180..180), so a route over the date
/// line is drawn as one line.
pub fn great_circle(a: LatLon, b: LatLon, steps: usize) -> Vec<LatLon> {
    let to_vec = |p: LatLon| {
        let (lat, lon) = (p.lat.to_radians(), p.lon.to_radians());
        [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()]
    };
    let (va, vb) = (to_vec(a), to_vec(b));
    let dot = (va[0] * vb[0] + va[1] * vb[1] + va[2] * vb[2]).clamp(-1.0, 1.0);
    let omega = dot.acos();
    let steps = steps.max(1);
    let mut out: Vec<LatLon> = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        #[allow(clippy::cast_precision_loss, reason = "a few hundred steps")]
        let t = i as f64 / steps as f64;
        let point = if omega < 1e-9 {
            a
        } else {
            let (sa, sb) = (
                ((1.0 - t) * omega).sin() / omega.sin(),
                (t * omega).sin() / omega.sin(),
            );
            let v = [0, 1, 2].map(|k| sa * va[k] + sb * vb[k]);
            LatLon::new(
                v[2].atan2(v[0].hypot(v[1])).to_degrees(),
                v[1].atan2(v[0]).to_degrees(),
            )
        };
        let lon = match out.last() {
            Some(prev) => unwrap_lon(prev.lon, point.lon),
            None => point.lon,
        };
        out.push(LatLon::new(point.lat, lon));
    }
    out
}

/// `lon` moved by whole turns to be within 180° of `reference`.
pub fn unwrap_lon(reference: f64, lon: f64) -> f64 {
    let mut lon = lon;
    while lon - reference > 180.0 {
        lon -= 360.0;
    }
    while reference - lon > 180.0 {
        lon += 360.0;
    }
    lon
}

/// Initial course from `a` to `b`, in degrees clockwise from north.
pub fn bearing(a: LatLon, b: LatLon) -> f64 {
    let (la1, la2) = (a.lat.to_radians(), b.lat.to_radians());
    let dlon = (b.lon - a.lon).to_radians();
    let y = dlon.sin() * la2.cos();
    let x = la1.cos() * la2.sin() - la1.sin() * la2.cos() * dlon.cos();
    (y.atan2(x).to_degrees() + 360.0) % 360.0
}

/// The point reached from `from` after `km` along the initial course
/// `course` (degrees from north).
pub fn travel(from: LatLon, course: f64, km: f64) -> LatLon {
    let (la1, lo1) = (from.lat.to_radians(), from.lon.to_radians());
    let (d, c) = (km / EARTH_RADIUS_KM, course.to_radians());
    let la2 = (la1.sin() * d.cos() + la1.cos() * d.sin() * c.cos()).asin();
    let lo2 = lo1 + (c.sin() * d.sin() * la1.cos()).atan2(d.cos() - la1.sin() * la2.sin());
    LatLon::new(la2.to_degrees(), unwrap_lon(from.lon, lo2.to_degrees()))
}

/// The coastlines of the land masses (Natural Earth 1:110m, public
/// domain), one closed ring of (longitude, latitude) per polygon.
pub fn land() -> &'static [Vec<(f32, f32)>] {
    static LAND: LazyLock<Vec<Vec<(f32, f32)>>> = LazyLock::new(|| decode(LAND_BIN));
    &LAND
}

/// Little-endian `u16` ring count, then per ring a `u16` point count and
/// `i16` pairs of tenths of a degree.
const LAND_BIN: &[u8] = include_bytes!("land.bin");

fn decode(bytes: &[u8]) -> Vec<Vec<(f32, f32)>> {
    let mut words = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes(*c));
    // Counts are stored as u16; reinterpret the bits.
    #[allow(clippy::cast_sign_loss, reason = "u16 counts read as i16 words")]
    let count = |words: &mut dyn Iterator<Item = i16>| words.next().map_or(0, |w| w as u16);
    let rings = count(&mut words);
    (0..rings)
        .map(|_| {
            let n = count(&mut words);
            (0..n)
                .filter_map(|_| {
                    let lon = words.next()?;
                    let lat = words.next()?;
                    Some((f32::from(lon) / 10.0, f32::from(lat) / 10.0))
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LHR: LatLon = LatLon::new(51.47, -0.4543);
    const SCL: LatLon = LatLon::new(-33.393, -70.7858);

    #[test]
    fn distances_and_courses() {
        let d = distance_km(LHR, SCL);
        assert!((d - 11_650.0).abs() < 50.0, "{d}");
        let b = bearing(LHR, SCL);
        assert!((200.0..240.0).contains(&b), "{b}");
    }

    #[test]
    fn arcs() {
        let arc = great_circle(LHR, SCL, 64);
        assert_eq!(arc.len(), 65);
        assert!((arc[0].lat - LHR.lat).abs() < 1e-6);
        assert!((arc[64].lon - SCL.lon).abs() < 1e-6);
        // Tokyo to Los Angeles crosses the date line without a jump.
        let pacific = great_circle(LatLon::new(35.55, 139.78), LatLon::new(33.94, -118.4), 32);
        assert!(
            pacific
                .windows(2)
                .all(|w| (w[1].lon - w[0].lon).abs() < 20.0)
        );
        assert!((pacific[32].lon - (360.0 - 118.4)).abs() < 1e-6);
    }

    #[test]
    fn map() {
        let land = land();
        assert!(land.len() > 100);
        assert!(land.iter().all(|r| r.len() >= 4));
        assert!(
            land.iter()
                .flatten()
                .all(|&(lon, lat)| lon.abs() <= 180.0 && lat.abs() <= 90.0)
        );
    }
}
