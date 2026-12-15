//! Reading the places Open-Meteo's search finds.

use cosmic_weather_core::{Error, Location};
use serde::Deserialize;

use crate::SERVICE;

#[derive(Debug, Deserialize)]
struct Answer {
    /// Missing when nothing was found.
    #[serde(default)]
    results: Vec<Place>,
}

#[derive(Debug, Deserialize)]
struct Place {
    name: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    country: String,
    #[serde(default)]
    country_code: String,
    #[serde(default)]
    admin1: String,
    #[serde(default)]
    timezone: String,
}

pub(crate) fn parse(json: &[u8]) -> Result<Vec<Location>, Error> {
    let answer: Answer =
        serde_json::from_slice(json).map_err(|error| Error::parse(SERVICE, error))?;
    Ok(answer
        .results
        .into_iter()
        .map(|place| Location {
            // A city state's region is the city again.
            region: if place.admin1 == place.name {
                String::new()
            } else {
                place.admin1
            },
            name: place.name,
            country: place.country,
            country_code: place.country_code,
            latitude: place.latitude,
            longitude: place.longitude,
            timezone: place.timezone,
            meteoswiss_point: None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_needs_only_a_name_and_where_it_is() {
        let places = parse(
            br#"{"results":[{"name":"Singapore","latitude":1.29,"longitude":103.85,
                "admin1":"Singapore","country":"Singapore"}]}"#,
        )
        .unwrap();
        assert_eq!(places[0].whereabouts(), "Singapore");
        assert_eq!(places[0].timezone, "");
        assert!(parse(b"{}").unwrap().is_empty());
        assert!(matches!(
            parse(br#"{"results":[{"name":"x"}]}"#),
            Err(Error::Parse { .. })
        ));
    }
}
