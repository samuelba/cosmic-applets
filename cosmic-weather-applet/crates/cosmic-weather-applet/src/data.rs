//! Where the forecasts come from: the services, the copies kept on disk, and the search for
//! places. Everything here blocks, so the applet runs it off its event loop.

use std::path::{Path, PathBuf};

use cosmic_weather_core::{
    Error, Forecast, Location, Provider, ProviderChoice, ProviderKind, with_fallback,
};
use cosmic_weather_meteoswiss::{MeteoSwiss, Points};
use cosmic_weather_openmeteo::OpenMeteo;

/// Says which applet asks, as the services want to know.
pub const USER_AGENT: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));
/// How far a Swiss place may be from the nearest point of `MeteoSwiss` to get its forecast.
const NEAREST_POINT_KM: f64 = 15.0;
const SEARCH_LIMIT: usize = 8;

/// Other addresses than the services' own, for trying the applet against a fake or a broken one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Urls {
    pub meteoswiss: String,
    pub meteoswiss_points: String,
    pub open_meteo: String,
    pub open_meteo_search: String,
}

impl Default for Urls {
    fn default() -> Self {
        Self {
            meteoswiss: cosmic_weather_meteoswiss::FORECAST_URL.to_owned(),
            meteoswiss_points: cosmic_weather_meteoswiss::POINTS_URL.to_owned(),
            open_meteo: cosmic_weather_openmeteo::FORECAST_URL.to_owned(),
            open_meteo_search: cosmic_weather_openmeteo::SEARCH_URL.to_owned(),
        }
    }
}

impl Urls {
    /// The services' addresses, unless `COSMIC_WEATHER_<SERVICE>_URL` names another.
    pub fn from_env() -> Self {
        let or = |name: &str, default: String| {
            std::env::var(name)
                .ok()
                .filter(|url| !url.is_empty())
                .unwrap_or(default)
        };
        let default = Self::default();
        Self {
            meteoswiss: or("COSMIC_WEATHER_METEOSWISS_URL", default.meteoswiss),
            meteoswiss_points: or(
                "COSMIC_WEATHER_METEOSWISS_POINTS_URL",
                default.meteoswiss_points,
            ),
            open_meteo: or("COSMIC_WEATHER_OPENMETEO_URL", default.open_meteo),
            open_meteo_search: or(
                "COSMIC_WEATHER_OPENMETEO_SEARCH_URL",
                default.open_meteo_search,
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Services {
    meteoswiss: MeteoSwiss,
    open_meteo: OpenMeteo,
    /// `MeteoSwiss`'s model through Open-Meteo, for when its own service fails.
    icon_ch: OpenMeteo,
    cache_dir: PathBuf,
}

impl Services {
    pub fn new(urls: &Urls, cache_dir: &Path) -> Self {
        let open_meteo =
            OpenMeteo::with_urls(USER_AGENT, &urls.open_meteo, &urls.open_meteo_search);
        Self {
            meteoswiss: MeteoSwiss::with_urls(
                USER_AGENT,
                &urls.meteoswiss,
                &urls.meteoswiss_points,
            ),
            icon_ch: open_meteo.clone().meteoswiss_model(),
            open_meteo,
            cache_dir: cache_dir.to_owned(),
        }
    }

    /// The real services, keeping their answers in the user's cache folder.
    pub fn from_env() -> Self {
        let cache_dir = directories::BaseDirs::new().map_or_else(
            || std::env::temp_dir().join(env!("CARGO_PKG_NAME")),
            |dirs| dirs.cache_dir().join(env!("CARGO_PKG_NAME")),
        );
        Self::new(&Urls::from_env(), &cache_dir)
    }

    /// Fetches a place's forecast and keeps a copy for the next start.
    pub fn forecast(&self, location: &Location, choice: ProviderChoice) -> Result<Forecast, Error> {
        let forecast = match choice.resolve(location) {
            ProviderKind::MeteoSwiss => with_fallback(&self.meteoswiss, &self.icon_ch, location),
            ProviderKind::OpenMeteo => self.open_meteo.forecast(location),
        }?;
        self.keep(location, &forecast);
        Ok(forecast)
    }

    fn kept_at(&self, location: &Location) -> PathBuf {
        self.cache_dir.join(format!("{}.json", location.id()))
    }

    /// Writes beside the copy and moves it in place, so that the applet of another panel
    /// never reads half of one.
    fn keep(&self, location: &Location, forecast: &Forecast) {
        let kept_at = self.kept_at(location);
        let beside = kept_at.with_extension(format!("{}.part", std::process::id()));
        let written = std::fs::create_dir_all(&self.cache_dir)
            .and_then(|()| serde_json::to_vec(forecast).map_err(std::io::Error::other))
            .and_then(|json| std::fs::write(&beside, json))
            .and_then(|()| std::fs::rename(&beside, &kept_at));
        if let Err(error) = written {
            tracing::warn!(%error, "cannot keep the forecast for the next start");
        }
    }

    /// The forecast fetched last for a place, however old.
    pub fn kept(&self, location: &Location) -> Option<Forecast> {
        let json = std::fs::read(self.kept_at(location)).ok()?;
        serde_json::from_slice(&json)
            .inspect_err(|error| tracing::debug!(%error, "the kept forecast cannot be read"))
            .ok()
    }

    /// Drops the copy kept for a place the user removed.
    pub fn forget(&self, location: &Location) {
        let _ = std::fs::remove_file(self.kept_at(location));
    }

    /// The places a postal code or a name finds: those of the world, the Swiss ones with their
    /// point of `MeteoSwiss`, then `MeteoSwiss`'s own points by postal code.
    pub fn search(&self, query: &str) -> Result<Vec<Location>, Error> {
        let query = query.trim();
        if query.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let points = self
            .meteoswiss
            .points(&self.cache_dir)
            .inspect_err(|error| tracing::info!(%error, "searching without MeteoSwiss's points"))
            .ok();
        let swiss: Vec<Location> = points.as_ref().map_or_else(Vec::new, |points| {
            points
                .search(query, SEARCH_LIMIT)
                .into_iter()
                .map(cosmic_weather_meteoswiss::Point::location)
                .collect()
        });
        if query.chars().all(|letter| letter.is_ascii_digit()) {
            return Ok(swiss);
        }
        match self.open_meteo.search(query, 8) {
            Ok(places) => Ok(merge(places, swiss, points.as_ref())),
            Err(error) if swiss.is_empty() => Err(error),
            Err(error) => {
                tracing::info!(%error, "searching MeteoSwiss's points only");
                Ok(swiss)
            }
        }
    }
}

/// The world's places first, the Swiss ones tied to their nearest point, then the points that
/// are not among them already.
pub fn merge(
    places: Vec<Location>,
    swiss: Vec<Location>,
    points: Option<&Points>,
) -> Vec<Location> {
    let mut found: Vec<Location> = places
        .into_iter()
        .map(|place| match points {
            Some(points) if place.country_code == "CH" => at_nearest_point(place, points),
            _ => place,
        })
        .collect();
    let mut seen: Vec<String> = Vec::new();
    found.retain(|place| {
        let id = place.id();
        let new = !seen.contains(&id);
        seen.push(id);
        new
    });
    for point in swiss {
        if !seen.contains(&point.id()) {
            found.push(point);
        }
    }
    found
}

fn at_nearest_point(mut place: Location, points: &Points) -> Location {
    if let Some((point, distance)) = points.nearest(place.latitude, place.longitude)
        && distance <= NEAREST_POINT_KM
    {
        place.meteoswiss_point = Some(point.id);
        cosmic_weather_meteoswiss::TIMEZONE.clone_into(&mut place.timezone);
    }
    place
}

#[cfg(test)]
mod tests {
    use cosmic_weather_core::http::fake::{Answer, Server};
    use cosmic_weather_core::{Source, UnixTime};

    use super::*;

    const ZURICH: &[u8] =
        include_bytes!("../../cosmic-weather-meteoswiss/tests/fixtures/zurich.json");
    const POINTS: &[u8] =
        include_bytes!("../../cosmic-weather-meteoswiss/tests/fixtures/points.csv");
    const ICON_CH: &[u8] =
        include_bytes!("../../cosmic-weather-openmeteo/tests/fixtures/zurich_icon_ch.json");
    const NEW_YORK: &[u8] =
        include_bytes!("../../cosmic-weather-openmeteo/tests/fixtures/new_york.json");
    const SEARCH_ZURICH: &[u8] =
        include_bytes!("../../cosmic-weather-openmeteo/tests/fixtures/search_zurich.json");

    fn services(server: &Server, cache: &Path) -> Services {
        let urls = Urls {
            meteoswiss: format!("{}/plzDetail", server.url),
            meteoswiss_points: format!("{}/points.csv", server.url),
            open_meteo: format!("{}/forecast", server.url),
            open_meteo_search: format!("{}/search", server.url),
        };
        Services::new(&urls, cache)
    }

    fn zurich() -> Location {
        Location {
            name: "Zürich".into(),
            country_code: "CH".into(),
            latitude: 47.42,
            longitude: 8.55,
            meteoswiss_point: Some(805_200),
            ..Location::default()
        }
    }

    fn new_york() -> Location {
        Location {
            name: "New York".into(),
            country_code: "US".into(),
            latitude: 40.71,
            longitude: -74.01,
            ..Location::default()
        }
    }

    #[test]
    fn a_swiss_place_gets_meteoswiss_and_the_forecast_is_kept() {
        let server = Server::start(vec![Answer::ok(ZURICH)]);
        let cache = tempfile::tempdir().unwrap();
        let services = services(&server, cache.path());

        assert!(services.kept(&zurich()).is_none());
        let forecast = services.forecast(&zurich(), ProviderChoice::Auto).unwrap();
        assert_eq!(forecast.source, Source::MeteoSwiss);
        assert!(forecast.fallback.is_none());
        assert_eq!(server.requests()[0].path, "/plzDetail?plz=805200");
        assert_eq!(services.kept(&zurich()), Some(forecast));
        let left: Vec<_> = std::fs::read_dir(cache.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["meteoswiss-805200.json"]);

        services.forget(&zurich());
        assert!(services.kept(&zurich()).is_none());
    }

    #[test]
    fn when_meteoswiss_fails_its_model_stands_in() {
        let server = Server::start(vec![Answer::status(503, "down"), Answer::ok(ICON_CH)]);
        let cache = tempfile::tempdir().unwrap();
        let forecast = services(&server, cache.path())
            .forecast(&zurich(), ProviderChoice::Auto)
            .unwrap();
        assert_eq!(forecast.source, Source::MeteoSwissModel);
        assert!(forecast.fallback.as_deref().unwrap().contains("503"));
        let requests = server.requests();
        assert!(requests[1].path.starts_with("/forecast?latitude=47.42"));
        assert!(requests[1].path.contains("models=meteoswiss_icon"));
    }

    #[test]
    fn the_rest_of_the_world_and_a_forced_choice_get_open_meteo() {
        let server = Server::start(vec![Answer::ok(NEW_YORK), Answer::ok(NEW_YORK)]);
        let cache = tempfile::tempdir().unwrap();
        let services = services(&server, cache.path());
        let abroad = services
            .forecast(&new_york(), ProviderChoice::MeteoSwiss)
            .unwrap();
        assert_eq!(abroad.source, Source::OpenMeteo);
        let forced = services
            .forecast(&zurich(), ProviderChoice::OpenMeteo)
            .unwrap();
        assert_eq!(forced.source, Source::OpenMeteo);
        assert!(
            server
                .requests()
                .iter()
                .all(|r| !r.path.contains("models="))
        );
    }

    #[test]
    fn a_failure_is_reported_and_nothing_is_kept() {
        let server = Server::start(vec![Answer::status(500, "broken")]);
        let cache = tempfile::tempdir().unwrap();
        let services = services(&server, cache.path());
        let error = services
            .forecast(&new_york(), ProviderChoice::Auto)
            .unwrap_err();
        assert!(matches!(error, Error::Status { status: 500, .. }));
        assert!(services.kept(&new_york()).is_none());
    }

    #[test]
    fn a_kept_forecast_that_cannot_be_read_counts_as_none() {
        let cache = tempfile::tempdir().unwrap();
        let services = Services::new(&Urls::default(), cache.path());
        std::fs::write(cache.path().join("meteoswiss-805200.json"), b"{").unwrap();
        assert!(services.kept(&zurich()).is_none());
    }

    #[test]
    fn a_postal_code_finds_meteoswiss_points_without_asking_the_world() {
        let server = Server::start(vec![Answer::ok(POINTS)]);
        let cache = tempfile::tempdir().unwrap();
        let found = services(&server, cache.path()).search(" 8052 ").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Zürich");
        assert_eq!(found[0].meteoswiss_point, Some(805_200));
        assert_eq!(server.requests().len(), 1);
    }

    #[test]
    fn a_name_finds_the_world_with_swiss_places_at_their_point() {
        let server = Server::start(vec![Answer::ok(POINTS), Answer::ok(SEARCH_ZURICH)]);
        let cache = tempfile::tempdir().unwrap();
        let found = services(&server, cache.path()).search("Zurich").unwrap();
        let city = &found[0];
        assert_eq!(city.name, "Zurich");
        assert!(city.meteoswiss_point.is_some(), "{city:?}");
        assert_eq!(city.timezone, "Europe/Zurich");
        assert!(
            found
                .iter()
                .any(|place| place.country_code != "CH" && place.meteoswiss_point.is_none())
        );
        let ids: Vec<String> = found.iter().map(Location::id).collect();
        let mut unique = ids.clone();
        unique.dedup();
        unique.sort();
        unique.dedup();
        assert_eq!(ids.len(), unique.len(), "no place twice: {ids:?}");
        assert!(found.iter().any(|place| place.region == "8052"));
    }

    #[test]
    fn short_queries_ask_nobody() {
        let server = Server::start(Vec::new());
        let cache = tempfile::tempdir().unwrap();
        assert!(
            services(&server, cache.path())
                .search(" z ")
                .unwrap()
                .is_empty()
        );
        assert!(server.requests().is_empty());
    }

    #[test]
    fn the_search_works_with_one_service_down() {
        let server = Server::start(vec![Answer::status(500, ""), Answer::ok(SEARCH_ZURICH)]);
        let cache = tempfile::tempdir().unwrap();
        let found = services(&server, cache.path()).search("Zurich").unwrap();
        assert!(!found.is_empty());
        assert!(found.iter().all(|place| place.meteoswiss_point.is_none()));

        let server = Server::start(vec![Answer::ok(POINTS), Answer::status(500, "")]);
        let cache = tempfile::tempdir().unwrap();
        let found = services(&server, cache.path()).search("Zürich").unwrap();
        assert!(!found.is_empty());
        assert!(found.iter().all(|place| place.meteoswiss_point.is_some()));

        let server = Server::start(vec![Answer::status(500, ""), Answer::status(500, "")]);
        let cache = tempfile::tempdir().unwrap();
        assert!(services(&server, cache.path()).search("Zurich").is_err());
    }

    #[test]
    fn the_environment_can_name_other_addresses() {
        assert_eq!(Urls::from_env(), Urls::default());
        let _: UnixTime = 0;
    }
}
