//! A place the applet shows the weather of.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Location {
    pub name: String,
    /// The canton, state or region, when known.
    pub region: String,
    pub country: String,
    /// The ISO 3166 code, e.g. `CH`.
    pub country_code: String,
    pub latitude: f64,
    pub longitude: f64,
    /// The IANA time zone, e.g. `Europe/Zurich`.
    pub timezone: String,
    /// The nearest point `MeteoSwiss` has a local forecast for, when the place is in Switzerland.
    pub meteoswiss_point: Option<u32>,
}

impl Location {
    /// A name that tells this place from every other one, also as a file name.
    pub fn id(&self) -> String {
        match self.meteoswiss_point {
            Some(point) => format!("meteoswiss-{point}"),
            None => format!("{:.3}_{:.3}", self.latitude, self.longitude),
        }
    }

    /// Where the place is, e.g. `Canton of Zurich, Switzerland`.
    pub fn whereabouts(&self) -> String {
        [self.region.as_str(), self.country.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// How far a point is from here as the crow flies, in kilometres.
    pub fn distance_km(&self, latitude: f64, longitude: f64) -> f64 {
        distance_km((self.latitude, self.longitude), (latitude, longitude))
    }
}

/// The great-circle distance between two points given as latitude and longitude, in kilometres.
pub(crate) fn distance_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    const EARTH_RADIUS_KM: f64 = 6371.0;
    let (lat_a, lat_b) = (a.0.to_radians(), b.0.to_radians());
    let half_lat = (lat_b - lat_a) / 2.0;
    let half_lon = (b.1 - a.1).to_radians() / 2.0;
    let h = half_lat.sin().powi(2) + lat_a.cos() * lat_b.cos() * half_lon.sin().powi(2);
    2.0 * EARTH_RADIUS_KM * h.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zurich() -> Location {
        Location {
            name: "Zürich".into(),
            region: "Canton of Zurich".into(),
            country: "Switzerland".into(),
            country_code: "CH".into(),
            latitude: 47.424_25,
            longitude: 8.547_253,
            timezone: "Europe/Zurich".into(),
            meteoswiss_point: Some(805_200),
        }
    }

    #[test]
    fn places_are_told_apart() {
        let zurich = zurich();
        assert_eq!(zurich.id(), "meteoswiss-805200");
        assert_eq!(zurich.whereabouts(), "Canton of Zurich, Switzerland");
        let new_york = Location {
            name: "New York".into(),
            country: "United States".into(),
            latitude: 40.7143,
            longitude: -74.006,
            ..Location::default()
        };
        assert_eq!(new_york.id(), "40.714_-74.006");
        assert_eq!(new_york.whereabouts(), "United States");
        assert_eq!(Location::default().whereabouts(), "");
    }

    #[test]
    fn distances_are_as_the_crow_flies() {
        let zurich = zurich();
        assert!(zurich.distance_km(zurich.latitude, zurich.longitude) < 1e-9);
        let to_bern = zurich.distance_km(46.948, 7.447);
        assert!((95.0..105.0).contains(&to_bern), "{to_bern}");
        let to_new_york = zurich.distance_km(40.7143, -74.006);
        assert!((6300.0..6400.0).contains(&to_new_york), "{to_new_york}");
    }
}
