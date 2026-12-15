//! What every source of forecasts does, and which one a place gets.

use serde::{Deserialize, Serialize};

use crate::{Error, Forecast, Location};

/// A source of forecasts. Fetching blocks: the applet runs it off its event loop.
pub trait Provider {
    fn forecast(&self, location: &Location) -> Result<Forecast, Error>;
}

/// Which source the user wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ProviderChoice {
    /// `MeteoSwiss` for places in Switzerland, Open-Meteo for the rest of the world.
    #[default]
    Auto,
    MeteoSwiss,
    OpenMeteo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderKind {
    MeteoSwiss,
    OpenMeteo,
}

impl ProviderChoice {
    pub const ALL: [Self; 3] = [Self::Auto, Self::MeteoSwiss, Self::OpenMeteo];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automatic",
            Self::MeteoSwiss => "MeteoSwiss",
            Self::OpenMeteo => "Open-Meteo",
        }
    }

    /// The source a place gets: `MeteoSwiss` only has forecasts for its own points.
    pub fn resolve(self, location: &Location) -> ProviderKind {
        match self {
            Self::Auto | Self::MeteoSwiss if location.meteoswiss_point.is_some() => {
                ProviderKind::MeteoSwiss
            }
            _ => ProviderKind::OpenMeteo,
        }
    }
}

/// The primary source's forecast, or the fallback's when the primary fails. The forecast then
/// says why it is not the primary's. When both fail, the primary's error is the one to show.
pub fn with_fallback(
    primary: &dyn Provider,
    fallback: &dyn Provider,
    location: &Location,
) -> Result<Forecast, Error> {
    let error = match primary.forecast(location) {
        Ok(forecast) => return Ok(forecast),
        Err(error) => error,
    };
    match fallback.forecast(location) {
        Ok(mut forecast) => {
            forecast.fallback = Some(error.to_string());
            Ok(forecast)
        }
        Err(_) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Source;

    struct Fake(Result<Source, Error>);

    impl Provider for Fake {
        fn forecast(&self, _location: &Location) -> Result<Forecast, Error> {
            self.0.clone().map(|source| Forecast::empty(source, 0, ""))
        }
    }

    fn down(service: &str) -> Error {
        Error::Network {
            service: service.into(),
            reason: "down".into(),
        }
    }

    #[test]
    fn switzerland_gets_meteoswiss_unless_told_otherwise() {
        let swiss = Location {
            meteoswiss_point: Some(805_200),
            ..Location::default()
        };
        let abroad = Location::default();
        assert_eq!(
            ProviderChoice::Auto.resolve(&swiss),
            ProviderKind::MeteoSwiss
        );
        assert_eq!(
            ProviderChoice::Auto.resolve(&abroad),
            ProviderKind::OpenMeteo
        );
        assert_eq!(
            ProviderChoice::MeteoSwiss.resolve(&abroad),
            ProviderKind::OpenMeteo
        );
        assert_eq!(
            ProviderChoice::OpenMeteo.resolve(&swiss),
            ProviderKind::OpenMeteo
        );
        assert_eq!(
            ProviderChoice::ALL.map(ProviderChoice::label),
            ["Automatic", "MeteoSwiss", "Open-Meteo"]
        );
    }

    #[test]
    fn the_fallback_steps_in_and_says_why() {
        let location = Location::default();
        let fine = with_fallback(
            &Fake(Ok(Source::MeteoSwiss)),
            &Fake(Ok(Source::MeteoSwissModel)),
            &location,
        )
        .unwrap();
        assert_eq!((fine.source, fine.fallback), (Source::MeteoSwiss, None));

        let fell_back = with_fallback(
            &Fake(Err(down("MeteoSwiss"))),
            &Fake(Ok(Source::MeteoSwissModel)),
            &location,
        )
        .unwrap();
        assert_eq!(fell_back.source, Source::MeteoSwissModel);
        assert_eq!(
            fell_back.fallback.as_deref(),
            Some("cannot reach MeteoSwiss: down")
        );

        let both_down = with_fallback(
            &Fake(Err(down("MeteoSwiss"))),
            &Fake(Err(down("Open-Meteo"))),
            &location,
        );
        assert_eq!(both_down.unwrap_err(), down("MeteoSwiss"));
    }
}
