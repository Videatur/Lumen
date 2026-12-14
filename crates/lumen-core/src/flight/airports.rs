//! The airports with scheduled flights (`OurAirports`, public domain), to
//! place the airports of a flight on the map.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::geo::LatLon;

/// `IATA\tICAO\tlat\tlon\tcity\tname` per line; `#` starts a comment.
const AIRPORTS: &str = include_str!("airports.tsv");

static TABLE: LazyLock<HashMap<&'static str, LatLon>> = LazyLock::new(|| {
    AIRPORTS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let iata = parts.next()?;
            let _icao = parts.next()?;
            let lat = parts.next()?.parse().ok()?;
            let lon = parts.next()?.parse().ok()?;
            Some((iata, LatLon::new(lat, lon)))
        })
        .collect()
});

/// Where the airport with IATA code `iata` is.
pub fn location(iata: &str) -> Option<LatLon> {
    TABLE.get(iata).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations() {
        assert!(TABLE.len() > 3000);
        assert!(location("CDG").is_some_and(|p| (p.lat - 49.009).abs() < 0.01));
        assert!(location("SLC").is_some_and(|p| (p.lon + 111.98).abs() < 0.01));
        assert_eq!(location("???"), None);
    }
}
