//! The WMO weather codes Open-Meteo gives (code table 4677, the few it uses).

use cosmic_weather_core::Condition;

/// From this share of the sky on, partly cloudy is mostly cloudy.
const MOSTLY_CLOUDY: f32 = 0.65;

/// The condition a code stands for. Code 2 covers half to most of the sky; `cloud_cover`, from
/// 0 to 1, says which. `None` for a code Open-Meteo does not use.
pub fn condition(code: u8, cloud_cover: Option<f32>) -> Option<Condition> {
    Some(match code {
        0 => Condition::Clear,
        1 => Condition::MostlyClear,
        2 if cloud_cover.is_some_and(|cover| cover >= MOSTLY_CLOUDY) => Condition::MostlyCloudy,
        2 => Condition::PartlyCloudy,
        3 => Condition::Overcast,
        // Fog, and fog that leaves rime.
        45 | 48 => Condition::Fog,
        51 | 53 | 55 => Condition::Drizzle,
        // Freezing drizzle and light freezing rain.
        56 | 57 | 66 => Condition::LightSleet,
        61 => Condition::LightRain,
        63 => Condition::Rain,
        // Heavy rain, and violent showers.
        65 | 82 => Condition::HeavyRain,
        // Freezing rain.
        67 => Condition::Sleet,
        // Light snow, and snow grains.
        71 | 77 => Condition::LightSnow,
        73 => Condition::Snow,
        // Heavy snow, and heavy snow showers.
        75 | 86 => Condition::HeavySnow,
        80 | 81 => Condition::RainShowers,
        85 => Condition::SnowShowers,
        // Thunderstorms, also with hail.
        95 | 96 | 99 => Condition::Thunderstorm,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every code Open-Meteo documents.
    const CODES: [u8; 28] = [
        0, 1, 2, 3, 45, 48, 51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 71, 73, 75, 77, 80, 81, 82, 85,
        86, 95, 96, 99,
    ];

    #[test]
    fn every_documented_code_has_a_condition() {
        for code in CODES {
            assert!(condition(code, None).is_some(), "{code}");
        }
        for code in (0..=u8::MAX).filter(|code| !CODES.contains(code)) {
            assert_eq!(condition(code, None), None, "{code}");
        }
    }

    #[test]
    fn codes_mean_what_the_wmo_says() {
        assert_eq!(condition(0, None), Some(Condition::Clear));
        assert_eq!(condition(3, Some(0.2)), Some(Condition::Overcast));
        assert_eq!(condition(48, None), Some(Condition::Fog));
        assert_eq!(condition(63, None), Some(Condition::Rain));
        assert_eq!(condition(67, None), Some(Condition::Sleet));
        assert_eq!(condition(77, None), Some(Condition::LightSnow));
        assert_eq!(condition(81, None), Some(Condition::RainShowers));
        assert_eq!(condition(99, None), Some(Condition::Thunderstorm));
    }

    #[test]
    fn the_cloud_cover_tells_partly_from_mostly_cloudy() {
        assert_eq!(condition(2, None), Some(Condition::PartlyCloudy));
        assert_eq!(condition(2, Some(0.5)), Some(Condition::PartlyCloudy));
        assert_eq!(condition(2, Some(0.65)), Some(Condition::MostlyCloudy));
        assert_eq!(condition(2, Some(0.79)), Some(Condition::MostlyCloudy));
    }
}
