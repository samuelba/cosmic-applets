//! The points `MeteoSwiss` makes local forecasts for, from its open data: one for each postal
//! code, and several for the large ones.

use std::path::Path;
use std::time::{Duration, SystemTime};

use cosmic_weather_core::http::Client;
use cosmic_weather_core::{Error, Location};

use crate::{SERVICE, TIMEZONE};

const CACHE_FILE: &str = "meteoswiss-points.csv";
const ETAG_FILE: &str = "meteoswiss-points.etag";
/// Postal codes change a few times a year.
const KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// The catalogue's `point_type_id` of a postal code; the others are stations and regions, which
/// the forecast service does not know.
const POSTAL_CODE: &str = "2";

#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    /// What the forecast service knows the point by. Mostly the postal code and two zeros, but
    /// not always: Lausanne's 1000 has the points 100025, 100026, …
    pub id: u32,
    pub postal_code: String,
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    /// For searching: the name in lower case without accents.
    folded: String,
}

impl Point {
    pub fn location(&self) -> Location {
        Location {
            name: self.name.clone(),
            region: self.postal_code.clone(),
            country: "Switzerland".to_owned(),
            country_code: "CH".to_owned(),
            latitude: self.latitude,
            longitude: self.longitude,
            timezone: TIMEZONE.to_owned(),
            meteoswiss_point: Some(self.id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Points(Vec<Point>);

impl Points {
    /// Reads the catalogue: Latin-1, `;` between the columns, which are found by their names.
    pub fn parse(csv: &[u8]) -> Result<Self, Error> {
        // Latin-1's bytes are the first 256 code points.
        let text: String = csv.iter().map(|byte| char::from(*byte)).collect();
        let mut lines = text.lines();
        let header: Vec<&str> = lines.next().unwrap_or_default().split(';').collect();
        let column = |name: &str| {
            header
                .iter()
                .position(|title| title.trim() == name)
                .ok_or_else(|| Error::parse(SERVICE, format!("its points have no {name}")))
        };
        let id = column("point_id")?;
        let kind = column("point_type_id")?;
        let postal_code = column("postal_code")?;
        let name = column("point_name")?;
        let latitude = column("point_coordinates_wgs84_lat")?;
        let longitude = column("point_coordinates_wgs84_lon")?;
        let points: Vec<Point> = lines
            .filter_map(|line| {
                let fields: Vec<&str> = line.split(';').map(str::trim).collect();
                if *fields.get(kind)? != POSTAL_CODE {
                    return None;
                }
                let name = (*fields.get(name)?).to_owned();
                Some(Point {
                    id: fields.get(id)?.parse().ok()?,
                    postal_code: (*fields.get(postal_code)?).to_owned(),
                    folded: fold(&name),
                    name,
                    latitude: fields.get(latitude)?.parse().ok()?,
                    longitude: fields.get(longitude)?.parse().ok()?,
                })
            })
            .collect();
        if points.is_empty() {
            return Err(Error::parse(SERVICE, "its list of points is empty"));
        }
        Ok(Self(points))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&Point> {
        self.0.iter().find(|point| point.id == id)
    }

    /// The points a query finds, the best first: digits are the beginning of a postal code,
    /// anything else is in the name, which may come with a postal code as in `8052 Zürich`.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&Point> {
        let (digits, words): (Vec<&str>, Vec<&str>) = query
            .split_whitespace()
            .partition(|word| word.bytes().all(|byte| byte.is_ascii_digit()));
        let code = digits.first().copied().unwrap_or_default();
        let name = fold(&words.join(" "));
        if code.is_empty() && name.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(u8, &Point)> = self
            .0
            .iter()
            .filter(|point| point.postal_code.starts_with(code))
            .filter_map(|point| {
                let rank = if name.is_empty() || point.folded == name {
                    0
                } else if point.folded.starts_with(&name) {
                    1
                } else if point.folded.contains(&name) {
                    2
                } else {
                    return None;
                };
                Some((rank, point))
            })
            .collect();
        found.sort_by(|(rank_a, a), (rank_b, b)| {
            (rank_a, &a.postal_code, &a.name).cmp(&(rank_b, &b.postal_code, &b.name))
        });
        found
            .into_iter()
            .take(limit)
            .map(|(_, point)| point)
            .collect()
    }

    /// The point nearest to a place, and how far it is in kilometres.
    pub fn nearest(&self, latitude: f64, longitude: f64) -> Option<(&Point, f64)> {
        self.0
            .iter()
            .map(|point| (point, point.location().distance_km(latitude, longitude)))
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
    }
}

/// Lower case without the accents of the Swiss languages, so `zurich` finds `Zürich`.
fn fold(name: &str) -> String {
    name.chars()
        .flat_map(char::to_lowercase)
        .map(|letter| match letter {
            'à' | 'á' | 'â' | 'ä' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

/// The catalogue from `cache_dir` while it is young, and from the service otherwise, which
/// sends it only when it changed. When the service cannot be reached, an old one still does.
pub(crate) fn load(
    client: &Client,
    url: &str,
    cache_dir: &Path,
    now: SystemTime,
) -> Result<Points, Error> {
    let file = cache_dir.join(CACHE_FILE);
    let etag_file = cache_dir.join(ETAG_FILE);
    let kept = std::fs::read(&file)
        .ok()
        .and_then(|csv| Points::parse(&csv).ok());
    let young = std::fs::metadata(&file)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| now.duration_since(modified).is_ok_and(|age| age < KEEP));
    if let (Some(points), true) = (&kept, young) {
        return Ok(points.clone());
    }

    let etag = kept
        .as_ref()
        .and_then(|_| std::fs::read_to_string(&etag_file).ok());
    let response = match client.get_if_changed(url, etag.as_deref().map(str::trim)) {
        Ok(response) => response,
        Err(error) => {
            let Some(points) = kept else {
                return Err(error);
            };
            tracing::info!(%error, "using the kept list of MeteoSwiss's points");
            return Ok(points);
        }
    };
    let Some(response) = response else {
        // Unchanged: it is young again.
        if let Err(error) = std::fs::File::open(&file).and_then(|file| file.set_modified(now)) {
            tracing::debug!(%error, "cannot touch the list of MeteoSwiss's points");
        }
        return kept.ok_or_else(|| Error::parse(SERVICE, "its points did not come"));
    };
    let points = match Points::parse(&response.body) {
        Ok(points) => points,
        Err(error) => return kept.ok_or(error),
    };
    let written = std::fs::create_dir_all(cache_dir)
        .and_then(|()| std::fs::write(&file, &response.body))
        .and_then(|()| std::fs::write(&etag_file, response.etag.unwrap_or_default()));
    if let Err(error) = written {
        tracing::warn!(%error, "cannot keep the list of MeteoSwiss's points");
    }
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fold_to_plain_lower_case() {
        assert_eq!(fold("Zürich"), "zurich");
        assert_eq!(fold("Genève"), "geneve");
        assert_eq!(fold("Delémont"), "delemont");
        assert_eq!(fold("St. Gallen"), "st. gallen");
    }

    #[test]
    fn a_catalogue_without_its_columns_or_points_is_refused() {
        for (csv, reason) in [
            ("", "no point_id"),
            ("point_id;point_type_id;postal_code;point_name", "wgs84_lat"),
            (
                "point_id;point_type_id;postal_code;point_name;point_coordinates_wgs84_lat;point_coordinates_wgs84_lon\n1;1;;Arosa;46.7;9.6\nx;2;8000;Bad;1;1\n9;2;8000",
                "is empty",
            ),
        ] {
            let error = Points::parse(csv.as_bytes()).unwrap_err();
            assert!(error.to_string().contains(reason), "{error}");
        }
        assert!(Points::default().is_empty());
    }
}
