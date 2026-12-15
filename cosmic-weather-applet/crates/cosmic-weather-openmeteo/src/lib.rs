//! Open-Meteo: forecasts for anywhere in the world from the national weather services' models,
//! and the search that finds a place by its name. Free for non-commercial use, without a key.

mod forecast;
mod search;
mod wmo;

use std::time::{SystemTime, UNIX_EPOCH};

use cosmic_weather_core::http::{Client, encode};
use cosmic_weather_core::{Error, Forecast, Location, Provider, Source, UnixTime};

pub use forecast::parse;
pub use wmo::condition;

pub const SERVICE: &str = "Open-Meteo";
pub const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
pub const SEARCH_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
/// `MeteoSwiss`'s ICON-CH1 for the first day and a half, then ICON-CH2, five days in all.
const METEOSWISS_MODEL: &str = "meteoswiss_icon_seamless";

/// What the forecast is asked for. The parser reads these names.
const QUERY: &str = "current=temperature_2m,apparent_temperature,relative_humidity_2m,is_day,\
weather_code,cloud_cover,wind_speed_10m,wind_direction_10m,wind_gusts_10m,precipitation\
&hourly=temperature_2m,apparent_temperature,precipitation,precipitation_probability,weather_code,\
cloud_cover,wind_speed_10m,wind_direction_10m,wind_gusts_10m,is_day,sunshine_duration,\
relative_humidity_2m,uv_index\
&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,\
precipitation_probability_max,sunrise,sunset,sunshine_duration,uv_index_max,wind_speed_10m_max,\
wind_gusts_10m_max,wind_direction_10m_dominant\
&timezone=auto&timeformat=unixtime&forecast_days=16";

#[derive(Debug, Clone)]
pub struct OpenMeteo {
    client: Client,
    forecast_url: String,
    search_url: String,
    source: Source,
}

impl OpenMeteo {
    /// Open-Meteo's own pick of models for each place. `user_agent` says which applet asks.
    pub fn new(user_agent: &str) -> Self {
        Self::with_urls(user_agent, FORECAST_URL, SEARCH_URL)
    }

    /// Talks to other addresses than Open-Meteo's, e.g. a fake service in a test.
    pub fn with_urls(user_agent: &str, forecast_url: &str, search_url: &str) -> Self {
        Self {
            client: Client::new(SERVICE, user_agent),
            forecast_url: forecast_url.to_owned(),
            search_url: search_url.to_owned(),
            source: Source::OpenMeteo,
        }
    }

    /// Asks for `MeteoSwiss`'s own model instead: what stands in for its local forecast.
    #[must_use]
    pub fn meteoswiss_model(mut self) -> Self {
        self.source = Source::MeteoSwissModel;
        self
    }

    /// The places a name finds, the most likely first.
    pub fn search(&self, name: &str, limit: u8) -> Result<Vec<Location>, Error> {
        let name = name.trim();
        if name.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let url = format!(
            "{}?name={}&count={limit}&language=en&format=json",
            self.search_url,
            encode(name)
        );
        search::parse(&self.client.get(&url)?.body)
    }
}

impl Provider for OpenMeteo {
    fn forecast(&self, location: &Location) -> Result<Forecast, Error> {
        let model = match self.source {
            Source::MeteoSwissModel => format!("&models={METEOSWISS_MODEL}"),
            Source::OpenMeteo | Source::MeteoSwiss => String::new(),
        };
        let url = format!(
            "{}?latitude={:.4}&longitude={:.4}&{QUERY}{model}",
            self.forecast_url, location.latitude, location.longitude
        );
        let response = self.client.get(&url)?;
        parse(&response.body, now(), self.source)
    }
}

fn now() -> UnixTime {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            UnixTime::try_from(elapsed.as_secs()).unwrap_or(UnixTime::MAX)
        })
}
