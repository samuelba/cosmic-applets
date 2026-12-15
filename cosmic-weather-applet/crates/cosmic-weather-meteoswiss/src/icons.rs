//! `MeteoSwiss`'s weather symbols: 1 to 42 by day, and the same plus 100 by night.

use cosmic_weather_core::Condition;

/// The condition a symbol stands for, and whether it is a night symbol. `None` for a number
/// that is not in `MeteoSwiss`'s list.
#[allow(
    clippy::match_same_arms,
    reason = "one line a symbol, in the order of MeteoSwiss's list"
)]
pub fn condition(symbol: u16) -> Option<(Condition, bool)> {
    use Condition::{
        Clear, Fog, HeavyRain, HeavySnow, HighClouds, LightRain, LightSleet, LightSnow,
        MostlyClear, MostlyCloudy, Overcast, PartlyCloudy, Rain, RainShowers, Sleet, SleetShowers,
        Snow, SnowShowers, ThunderShowers, Thunderstorm,
    };
    let night = symbol > 100;
    let day_symbol = if night { symbol - 100 } else { symbol };
    // The comments are MeteoSwiss's own descriptions of the day symbols.
    let condition = match day_symbol {
        1 => Clear,           // sunny
        2 => MostlyClear,     // mostly sunny, some clouds
        3 => PartlyCloudy,    // partly sunny, thick passing clouds
        4 => MostlyCloudy,    // overcast
        5 => Overcast,        // very cloudy
        6 => RainShowers,     // sunny intervals, isolated showers
        7 => SleetShowers,    // sunny intervals, isolated sleet
        8 => SnowShowers,     // sunny intervals, snow showers
        9 => RainShowers,     // overcast, some rain showers
        10 => SleetShowers,   // overcast, some sleet
        11 => SnowShowers,    // overcast, some snow showers
        12 => ThunderShowers, // sunny intervals, chance of thunderstorms
        13 => ThunderShowers, // sunny intervals, possible thunderstorms
        14 => LightRain,      // very cloudy, light rain
        15 => LightSleet,     // very cloudy, light sleet
        16 => LightSnow,      // very cloudy, light snow showers
        17 => Rain,           // very cloudy, intermittent rain
        18 => Sleet,          // very cloudy, intermittent sleet
        19 => Snow,           // very cloudy, intermittent snow
        20 => HeavyRain,      // very overcast with rain
        21 => Sleet,          // very overcast with frequent sleet
        22 => HeavySnow,      // very overcast with heavy snow
        23 => Thunderstorm,   // very overcast, slight chance of storms
        24 => Thunderstorm,   // very overcast with storms
        25 => Thunderstorm,   // very cloudy, very stormy
        26 => HighClouds,     // high clouds
        27 => Overcast,       // stratus
        28 => Fog,            // fog
        29 => RainShowers,    // sunny intervals, scattered showers
        30 => SnowShowers,    // sunny intervals, scattered snow showers
        31 => SleetShowers,   // sunny intervals, scattered sleet
        32 => RainShowers,    // sunny intervals, some showers
        33 => RainShowers,    // short sunny intervals, frequent rain
        34 => SnowShowers,    // short sunny intervals, frequent snowfalls
        35 => Overcast,       // overcast and dry
        36 => ThunderShowers, // partly sunny, slightly stormy
        37 => ThunderShowers, // partly sunny, stormy snow showers
        38 => ThunderShowers, // overcast, thundery showers
        39 => ThunderShowers, // overcast, thundery snow showers
        40 => Thunderstorm,   // very cloudy, slightly stormy
        41 => Thunderstorm,   // overcast, slightly stormy
        42 => Thunderstorm,   // very cloudy, thundery snow showers
        _ => return None,
    };
    Some((condition, night))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_symbol_of_the_list_has_a_condition_by_day_and_by_night() {
        for symbol in 1..=42 {
            let (by_day, night) = condition(symbol).unwrap();
            assert!(!night, "{symbol}");
            assert_eq!(condition(symbol + 100), Some((by_day, true)), "{symbol}");
        }
    }

    #[test]
    fn numbers_outside_the_list_have_none() {
        for symbol in [0, 43, 99, 100, 143, 200, 32767] {
            assert_eq!(condition(symbol), None, "{symbol}");
        }
    }

    #[test]
    fn symbols_mean_what_meteoswiss_says() {
        assert_eq!(condition(1), Some((Condition::Clear, false)));
        assert_eq!(condition(101), Some((Condition::Clear, true)));
        assert_eq!(condition(35), Some((Condition::Overcast, false)));
        assert_eq!(condition(17), Some((Condition::Rain, false)));
        assert_eq!(condition(122), Some((Condition::HeavySnow, true)));
        assert_eq!(condition(28), Some((Condition::Fog, false)));
        assert_eq!(condition(126), Some((Condition::HighClouds, true)));
        assert_eq!(condition(12), Some((Condition::ThunderShowers, false)));
        assert_eq!(condition(24), Some((Condition::Thunderstorm, false)));
        let used: std::collections::HashSet<_> = (1..=42)
            .filter_map(condition)
            .map(|(condition, _)| condition)
            .collect();
        // Drizzle is the only condition MeteoSwiss has no symbol for.
        assert_eq!(used.len(), Condition::ALL.len() - 1);
        assert!(!used.contains(&Condition::Drizzle));
    }
}
