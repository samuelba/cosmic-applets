//! `MeteoSwiss`'s local forecast, as its app and website show it for a postal code, and the list
//! of the points it is made for.
//!
//! The forecast comes from the app's own service, which is small and has everything the website
//! shows, but is not documented: when its answer cannot be read, the applet falls back to
//! `MeteoSwiss`'s model through Open-Meteo. The list of points is official open data.

mod forecast;
mod icons;
mod points;

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use cosmic_weather_core::http::Client;
use cosmic_weather_core::{Error, Forecast, Location, Provider, UnixTime};

pub use forecast::parse;
pub use icons::condition;
pub use points::{Point, Points};

pub const SERVICE: &str = "MeteoSwiss";
/// The time zone of every point.
pub const TIMEZONE: &str = "Europe/Zurich";
pub const FORECAST_URL: &str = "https://app-prod-ws.meteoswiss-app.ch/v1/plzDetail";
pub const POINTS_URL: &str = "https://data.geo.admin.ch/ch.meteoschweiz.ogd-local-forecasting/ogd-local-forecasting_meta_point.csv";

#[derive(Debug, Clone)]
pub struct MeteoSwiss {
    client: Client,
    forecast_url: String,
    points_url: String,
}

impl MeteoSwiss {
    /// `user_agent` says which applet asks.
    pub fn new(user_agent: &str) -> Self {
        Self::with_urls(user_agent, FORECAST_URL, POINTS_URL)
    }

    /// Talks to other addresses than `MeteoSwiss`'s, e.g. a fake service in a test.
    pub fn with_urls(user_agent: &str, forecast_url: &str, points_url: &str) -> Self {
        Self {
            client: Client::new(SERVICE, user_agent),
            forecast_url: forecast_url.to_owned(),
            points_url: points_url.to_owned(),
        }
    }

    /// The local forecast of one of the catalogue's postal-code points.
    pub fn forecast_of(&self, point: u32) -> Result<Forecast, Error> {
        let response = self
            .client
            .get(&format!("{}?plz={point}", self.forecast_url))?;
        parse(&response.body, now(), response.expires)
    }

    /// The points with a local forecast. The list is kept in `cache_dir` and asked for again
    /// after a month; without a connection, the kept one does.
    pub fn points(&self, cache_dir: &Path) -> Result<Points, Error> {
        points::load(&self.client, &self.points_url, cache_dir, SystemTime::now())
    }
}

impl Provider for MeteoSwiss {
    fn forecast(&self, location: &Location) -> Result<Forecast, Error> {
        let point = location.meteoswiss_point.ok_or_else(|| {
            Error::NoData(format!(
                "MeteoSwiss has no local forecast for {}",
                location.name
            ))
        })?;
        self.forecast_of(point)
    }
}

fn now() -> UnixTime {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            UnixTime::try_from(elapsed.as_secs()).unwrap_or(UnixTime::MAX)
        })
}
