//! Geoapify's geocoding (its autocomplete endpoint, which ranks places
//! by importance: `Roma` is the city, not a café named after it, as the
//! plain search answers) and place details: the URLs and the answers. The key goes in the query string (the only way Geoapify takes
//! it); the HTTP client leaves the query out of its error messages, so it
//! never reaches the logs.

use serde_json::Value;

use super::{BBox, Category, Details, MAX_PLACES, Place};
use crate::error::{Error, Result};
use crate::i18n::Lang;
use crate::util::percent_encode;

/// Opened while a place is typed.
pub(super) const HOME: &str = "https://api.geoapify.com/";

/// The search of `text`, in `lang`, preferring places in `country`.
pub(super) fn search_url(text: &str, lang: Lang, country: Option<&str>, key: &str) -> String {
    let bias = country.map_or_else(String::new, |c| format!("&bias=countrycode:{c}"));
    format!(
        "https://api.geoapify.com/v1/geocode/autocomplete?text={}&lang={}&limit={MAX_PLACES}&format=json{bias}&apiKey={}",
        percent_encode(text.trim()),
        lang.code(),
        percent_encode(key.trim()),
    )
}

/// The details of the place `id`, in `lang`.
pub(super) fn details_url(id: &str, lang: Lang, key: &str) -> String {
    format!(
        "https://api.geoapify.com/v2/place-details?id={}&features=details&lang={}&apiKey={}",
        percent_encode(id),
        lang.code(),
        percent_encode(key.trim()),
    )
}

fn invalid(what: &str) -> Error {
    Error::Platform(format!("unexpected answer from Geoapify ({what})"))
}

fn string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The places of a search (`format=json`), best first, without two at
/// the same spot with the same name.
pub fn parse_search(body: &[u8]) -> Result<Vec<Place>> {
    let root: Value = serde_json::from_slice(body).map_err(|_| invalid("search"))?;
    let results = root
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("search"))?;
    let mut places: Vec<Place> = Vec::new();
    for r in results {
        let (Some(lat), Some(lon)) = (
            r.get("lat").and_then(Value::as_f64),
            r.get("lon").and_then(Value::as_f64),
        ) else {
            continue;
        };
        let Some(id) = string(r, "place_id") else {
            continue;
        };
        let line1 = string(r, "address_line1");
        let line2 = string(r, "address_line2").unwrap_or_default();
        let name = string(r, "name")
            .or(line1.clone())
            .or_else(|| string(r, "formatted"))
            .unwrap_or_default();
        // The address under the name: without the name itself.
        let address = match &line1 {
            Some(line1) if *line1 != name && !line2.is_empty() => format!("{line1}, {line2}"),
            Some(line1) if *line1 != name => line1.clone(),
            _ => line2,
        };
        let category = r
            .get("category")
            .and_then(Value::as_str)
            .and_then(|c| Category::of_categories([c]))
            .unwrap_or_else(|| {
                Category::of_result_type(r.get("result_type").and_then(Value::as_str))
            });
        let bbox = r.get("bbox").and_then(|b| {
            Some(BBox {
                west: b.get("lon1")?.as_f64()?,
                south: b.get("lat1")?.as_f64()?,
                east: b.get("lon2")?.as_f64()?,
                north: b.get("lat2")?.as_f64()?,
            })
        });
        let duplicate = places
            .iter()
            .any(|p| p.name == name && (p.lat - lat).abs() < 1e-3 && (p.lon - lon).abs() < 1e-3);
        if !duplicate && !name.is_empty() {
            places.push(Place {
                id,
                name,
                address,
                lat,
                lon,
                category,
                bbox,
            });
        }
    }
    Ok(places)
}

/// The details of a place (`features=details`, `GeoJSON`).
pub fn parse_details(body: &[u8]) -> Result<Details> {
    let root: Value = serde_json::from_slice(body).map_err(|_| invalid("details"))?;
    let features = root
        .get("features")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("details"))?;
    let properties = features
        .iter()
        .filter_map(|f| f.get("properties"))
        .find(|p| p.get("feature_type").and_then(Value::as_str) == Some("details"))
        .or_else(|| features.first().and_then(|f| f.get("properties")));
    let Some(p) = properties else {
        return Ok(Details::default());
    };
    // `OpenStreetMap`'s own tags, for what Geoapify did not copy.
    let raw = p.get("datasource").and_then(|d| d.get("raw"));
    let from_raw = |keys: &[&str]| {
        let raw = raw?;
        keys.iter().find_map(|k| string(raw, k))
    };
    let contact = p.get("contact");
    let phone = contact
        .and_then(|c| string(c, "phone"))
        .or_else(|| from_raw(&["phone", "contact:phone"]))
        // Several numbers are separated by `;`: the first one.
        .map(|phone| {
            phone
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned()
        })
        .filter(|phone| !phone.is_empty());
    let website = string(p, "website")
        .or_else(|| contact.and_then(|c| string(c, "website")))
        .or_else(|| from_raw(&["website", "contact:website", "url"]))
        .filter(|w| w.starts_with("http://") || w.starts_with("https://"));
    let opening_hours = string(p, "opening_hours").or_else(|| from_raw(&["opening_hours"]));
    let categories = p
        .get("categories")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |c| {
            c.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        });
    Ok(Details {
        phone,
        website,
        opening_hours,
        categories,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            search_url("Walt Disney World", Lang::It, Some("it"), "k3y"),
            "https://api.geoapify.com/v1/geocode/autocomplete?text=Walt%20Disney%20World&lang=it&limit=5&format=json&bias=countrycode:it&apiKey=k3y"
        );
        assert_eq!(
            search_url("Big Ben", Lang::En, None, "k"),
            "https://api.geoapify.com/v1/geocode/autocomplete?text=Big%20Ben&lang=en&limit=5&format=json&apiKey=k"
        );
        assert_eq!(
            details_url("51ab", Lang::De, "k"),
            "https://api.geoapify.com/v2/place-details?id=51ab&features=details&lang=de&apiKey=k"
        );
    }

    #[test]
    fn search_answer() {
        let places = parse_search(include_bytes!("testdata/search_colosseo.json")).unwrap();
        // The fourth result repeats the first one.
        assert_eq!(places.len(), 3);
        let colosseo = &places[0];
        assert_eq!(colosseo.name, "Colosseo");
        assert_eq!(
            colosseo.address,
            "Piazza del Colosseo, 1, 00184 Roma RM, Italia"
        );
        assert_eq!(colosseo.category, Category::Attraction);
        assert!((colosseo.lat - 41.890_21).abs() < 1e-6);
        assert!(colosseo.bbox.is_some());
        // A metro station, named after it.
        assert_eq!(places[1].category, Category::Station);
        // A street: its name is the first address line.
        assert_eq!(places[2].name, "Via del Colosseo");
        assert_eq!(places[2].address, "00184 Roma RM, Italia");
        assert_eq!(places[2].category, Category::Street);
        assert!(parse_search(br#"{"results":[]}"#).unwrap().is_empty());
        assert!(parse_search(b"<html>").is_err());
    }

    #[test]
    fn details_answer() {
        let details = parse_details(include_bytes!("testdata/details_colosseo.json")).unwrap();
        assert_eq!(details.phone.as_deref(), Some("+39 06 3996 7700"));
        assert_eq!(details.website.as_deref(), Some("https://colosseo.it/"));
        assert_eq!(
            details.opening_hours.as_deref(),
            Some("Mo-Su 09:00-16:30; Dec 25 off; Jan 01 off")
        );
        assert_eq!(
            Category::of_categories(details.categories.iter().map(String::as_str)),
            Some(Category::Attraction)
        );
        // Contact read from the raw tags when Geoapify did not copy it.
        let raw = br#"{"features":[{"properties":{"feature_type":"details","datasource":{"raw":{"phone":"+39 06 1; +39 06 2","website":"www.x.it"}}}}]}"#;
        let details = parse_details(raw).unwrap();
        assert_eq!(details.phone.as_deref(), Some("+39 06 1"));
        // Not a link: not offered.
        assert_eq!(details.website, None);
        assert_eq!(
            parse_details(br#"{"features":[]}"#).unwrap(),
            Details::default()
        );
    }
}
