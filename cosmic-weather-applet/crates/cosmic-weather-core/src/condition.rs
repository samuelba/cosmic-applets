//! The weather in a word, as both providers' codes come down to.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Condition {
    Clear,
    MostlyClear,
    PartlyCloudy,
    MostlyCloudy,
    Overcast,
    /// Thin, high clouds the sun shines through.
    HighClouds,
    Fog,
    Drizzle,
    LightRain,
    Rain,
    HeavyRain,
    /// Showers between sunny spells.
    RainShowers,
    LightSleet,
    Sleet,
    SleetShowers,
    LightSnow,
    Snow,
    HeavySnow,
    SnowShowers,
    /// Thunderstorms between sunny spells.
    ThunderShowers,
    Thunderstorm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrecipitationKind {
    Rain,
    Sleet,
    Snow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Intensity {
    Light,
    Moderate,
    Heavy,
}

impl Condition {
    pub const ALL: [Self; 21] = [
        Self::Clear,
        Self::MostlyClear,
        Self::PartlyCloudy,
        Self::MostlyCloudy,
        Self::Overcast,
        Self::HighClouds,
        Self::Fog,
        Self::Drizzle,
        Self::LightRain,
        Self::Rain,
        Self::HeavyRain,
        Self::RainShowers,
        Self::LightSleet,
        Self::Sleet,
        Self::SleetShowers,
        Self::LightSnow,
        Self::Snow,
        Self::HeavySnow,
        Self::SnowShowers,
        Self::ThunderShowers,
        Self::Thunderstorm,
    ];

    /// What to call it; a clear sky is only sunny by day.
    pub fn label(self, night: bool) -> &'static str {
        match self {
            Self::Clear if night => "Clear",
            Self::Clear => "Sunny",
            Self::MostlyClear if night => "Mostly clear",
            Self::MostlyClear => "Mostly sunny",
            Self::PartlyCloudy => "Partly cloudy",
            Self::MostlyCloudy => "Mostly cloudy",
            Self::Overcast => "Overcast",
            Self::HighClouds => "High clouds",
            Self::Fog => "Fog",
            Self::Drizzle => "Drizzle",
            Self::LightRain => "Light rain",
            Self::Rain => "Rain",
            Self::HeavyRain => "Heavy rain",
            Self::RainShowers => "Showers",
            Self::LightSleet => "Light sleet",
            Self::Sleet => "Sleet",
            Self::SleetShowers => "Sleet showers",
            Self::LightSnow => "Light snow",
            Self::Snow => "Snow",
            Self::HeavySnow => "Heavy snow",
            Self::SnowShowers => "Snow showers",
            Self::ThunderShowers => "Thundery showers",
            Self::Thunderstorm => "Thunderstorm",
        }
    }

    /// What falls, and how hard.
    pub fn precipitation(self) -> Option<(PrecipitationKind, Intensity)> {
        use Intensity::{Heavy, Light, Moderate};
        use PrecipitationKind::{Rain, Sleet, Snow};
        match self {
            Self::Drizzle | Self::LightRain | Self::RainShowers => Some((Rain, Light)),
            Self::Rain | Self::ThunderShowers => Some((Rain, Moderate)),
            Self::HeavyRain | Self::Thunderstorm => Some((Rain, Heavy)),
            Self::LightSleet | Self::SleetShowers => Some((Sleet, Light)),
            Self::Sleet => Some((Sleet, Moderate)),
            Self::LightSnow | Self::SnowShowers => Some((Snow, Light)),
            Self::Snow => Some((Snow, Moderate)),
            Self::HeavySnow => Some((Snow, Heavy)),
            Self::Clear
            | Self::MostlyClear
            | Self::PartlyCloudy
            | Self::MostlyCloudy
            | Self::Overcast
            | Self::HighClouds
            | Self::Fog => None,
        }
    }

    pub fn thunder(self) -> bool {
        matches!(self, Self::ThunderShowers | Self::Thunderstorm)
    }

    /// Whether the sun or the moon shows, so that day and night look different.
    pub fn shows_sky(self) -> bool {
        matches!(
            self,
            Self::Clear
                | Self::MostlyClear
                | Self::PartlyCloudy
                | Self::MostlyCloudy
                | Self::HighClouds
                | Self::RainShowers
                | Self::SleetShowers
                | Self::SnowShowers
                | Self::ThunderShowers
        )
    }

    /// How much of the sky such weather usually covers, from 0 to 1, for when nobody measured.
    pub fn cloud_cover(self) -> f32 {
        match self {
            Self::Clear => 0.0,
            Self::MostlyClear => 0.2,
            Self::HighClouds => 0.3,
            Self::PartlyCloudy => 0.45,
            Self::RainShowers | Self::SleetShowers | Self::SnowShowers | Self::ThunderShowers => {
                0.6
            }
            Self::MostlyCloudy => 0.75,
            Self::Drizzle | Self::LightRain | Self::LightSleet | Self::LightSnow => 0.9,
            Self::Overcast
            | Self::Fog
            | Self::Rain
            | Self::HeavyRain
            | Self::Sleet
            | Self::Snow
            | Self::HeavySnow
            | Self::Thunderstorm => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_condition_has_its_own_label() {
        let labels: std::collections::HashSet<_> = Condition::ALL
            .iter()
            .map(|condition| condition.label(false))
            .collect();
        assert_eq!(labels.len(), Condition::ALL.len());
        assert_eq!(Condition::Clear.label(true), "Clear");
        assert_eq!(Condition::MostlyClear.label(true), "Mostly clear");
        assert_eq!(Condition::Rain.label(true), Condition::Rain.label(false));
    }

    #[test]
    fn what_falls_follows_from_the_condition() {
        assert_eq!(Condition::Clear.precipitation(), None);
        assert_eq!(
            Condition::HeavySnow.precipitation(),
            Some((PrecipitationKind::Snow, Intensity::Heavy))
        );
        assert_eq!(
            Condition::SleetShowers.precipitation(),
            Some((PrecipitationKind::Sleet, Intensity::Light))
        );
        assert!(Condition::Thunderstorm.thunder() && Condition::ThunderShowers.thunder());
        assert!(!Condition::Rain.thunder());
        for condition in Condition::ALL {
            let cover = condition.cloud_cover();
            assert!((0.0..=1.0).contains(&cover));
            if condition.precipitation().is_some() {
                assert!(cover >= 0.6, "{condition:?} falls from clouds");
            }
        }
        assert!(Condition::RainShowers.shows_sky() && !Condition::Rain.shows_sky());
        assert!(Intensity::Light < Intensity::Heavy);
    }
}
