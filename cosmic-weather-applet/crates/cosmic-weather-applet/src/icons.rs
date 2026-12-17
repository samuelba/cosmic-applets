//! The coloured weather icons, built in so they look the same under every icon theme.

use cosmic::widget::icon;
use cosmic_weather_core::Condition;

macro_rules! svg {
    ($name:literal) => {
        include_bytes!(concat!("../icons/", $name, ".svg")).as_slice()
    };
}

/// The small pictures that go with a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Glyph {
    Drop,
    Umbrella,
    Wind,
    Gust,
    Sunrise,
    Sunset,
    Sunshine,
    Humidity,
    Uv,
    Thermometer,
    /// A warning of a danger level from 1 to 5.
    Warning(u8),
    /// An arrow that points where the wind blows to, given where it comes from in degrees.
    WindFrom(u16),
}

fn condition_bytes(condition: Option<Condition>, night: bool) -> &'static [u8] {
    use Condition as C;
    let Some(condition) = condition else {
        return svg!("unknown");
    };
    match (condition, night) {
        (C::Clear, false) => svg!("clear-day"),
        (C::Clear, true) => svg!("clear-night"),
        (C::MostlyClear, false) => svg!("mostly-clear-day"),
        (C::MostlyClear, true) => svg!("mostly-clear-night"),
        (C::PartlyCloudy, false) => svg!("partly-cloudy-day"),
        (C::PartlyCloudy, true) => svg!("partly-cloudy-night"),
        (C::MostlyCloudy, false) => svg!("mostly-cloudy-day"),
        (C::MostlyCloudy, true) => svg!("mostly-cloudy-night"),
        (C::HighClouds, false) => svg!("high-clouds-day"),
        (C::HighClouds, true) => svg!("high-clouds-night"),
        (C::RainShowers, false) => svg!("rain-showers-day"),
        (C::RainShowers, true) => svg!("rain-showers-night"),
        (C::SleetShowers, false) => svg!("sleet-showers-day"),
        (C::SleetShowers, true) => svg!("sleet-showers-night"),
        (C::SnowShowers, false) => svg!("snow-showers-day"),
        (C::SnowShowers, true) => svg!("snow-showers-night"),
        (C::ThunderShowers, false) => svg!("thunder-showers-day"),
        (C::ThunderShowers, true) => svg!("thunder-showers-night"),
        (C::Overcast, _) => svg!("overcast"),
        (C::Fog, _) => svg!("fog"),
        (C::Drizzle, _) => svg!("drizzle"),
        (C::LightRain, _) => svg!("light-rain"),
        (C::Rain, _) => svg!("rain"),
        (C::HeavyRain, _) => svg!("heavy-rain"),
        (C::LightSleet, _) => svg!("light-sleet"),
        (C::Sleet, _) => svg!("sleet"),
        (C::LightSnow, _) => svg!("light-snow"),
        (C::Snow, _) => svg!("snow"),
        (C::HeavySnow, _) => svg!("heavy-snow"),
        (C::Thunderstorm, _) => svg!("thunderstorm"),
    }
}

fn glyph_bytes(glyph: Glyph) -> &'static [u8] {
    match glyph {
        Glyph::Drop => svg!("glyph-drop"),
        Glyph::Umbrella => svg!("glyph-umbrella"),
        Glyph::Wind => svg!("glyph-wind"),
        Glyph::Gust => svg!("glyph-gust"),
        Glyph::Sunrise => svg!("glyph-sunrise"),
        Glyph::Sunset => svg!("glyph-sunset"),
        Glyph::Sunshine => svg!("glyph-sunshine"),
        Glyph::Humidity => svg!("glyph-humidity"),
        Glyph::Uv => svg!("glyph-uv"),
        Glyph::Thermometer => svg!("glyph-thermometer"),
        Glyph::Warning(0..=2) => svg!("glyph-warning-2"),
        Glyph::Warning(3) => svg!("glyph-warning-3"),
        Glyph::Warning(4) => svg!("glyph-warning-4"),
        Glyph::Warning(_) => svg!("glyph-warning-5"),
        Glyph::WindFrom(degrees) => match compass(degrees) {
            0 => svg!("glyph-wind-from-n"),
            1 => svg!("glyph-wind-from-ne"),
            2 => svg!("glyph-wind-from-e"),
            3 => svg!("glyph-wind-from-se"),
            4 => svg!("glyph-wind-from-s"),
            5 => svg!("glyph-wind-from-sw"),
            6 => svg!("glyph-wind-from-w"),
            _ => svg!("glyph-wind-from-nw"),
        },
    }
}

/// Which of the eight winds a direction is nearest to, counting clockwise from north.
pub fn compass(degrees: u16) -> u8 {
    u8::try_from((u32::from(degrees % 360) * 2 + 45) / 90 % 8).unwrap_or(0)
}

/// The eight winds by name, as `compass` counts them.
pub const WINDS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

/// The icon of a condition by day or by night; a plain cloud when the condition is not known.
pub fn condition(condition: Option<Condition>, night: bool) -> icon::Handle {
    icon::from_svg_bytes(condition_bytes(condition, night)).symbolic(false)
}

/// The same icon for drawing on a canvas.
pub fn condition_svg(condition: Option<Condition>, night: bool) -> cosmic::iced::core::svg::Handle {
    cosmic::iced::core::svg::Handle::from_memory(condition_bytes(condition, night))
}

pub fn glyph(glyph: Glyph) -> icon::Handle {
    icon::from_svg_bytes(glyph_bytes(glyph)).symbolic(false)
}

/// The same picture for drawing on a canvas.
pub fn glyph_svg(glyph: Glyph) -> cosmic::iced::core::svg::Handle {
    cosmic::iced::core::svg::Handle::from_memory(glyph_bytes(glyph))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_svg(bytes: &[u8]) -> bool {
        bytes.starts_with(b"<svg") && bytes.ends_with(b"</svg>\n")
    }

    #[test]
    fn every_condition_has_an_icon_by_day_and_by_night() {
        for condition in Condition::ALL {
            let day = condition_bytes(Some(condition), false);
            let night = condition_bytes(Some(condition), true);
            assert!(is_svg(day) && is_svg(night), "{condition:?}");
            assert_eq!(day != night, condition.shows_sky(), "{condition:?}");
        }
        assert!(is_svg(condition_bytes(None, false)));
    }

    #[test]
    fn every_glyph_has_a_picture() {
        let mut glyphs = vec![
            Glyph::Drop,
            Glyph::Umbrella,
            Glyph::Wind,
            Glyph::Gust,
            Glyph::Sunrise,
            Glyph::Sunset,
            Glyph::Sunshine,
            Glyph::Humidity,
            Glyph::Uv,
            Glyph::Thermometer,
        ];
        glyphs.extend((0..=6).map(Glyph::Warning));
        glyphs.extend((0..8).map(|wind| Glyph::WindFrom(wind * 45)));
        for glyph in glyphs {
            assert!(is_svg(glyph_bytes(glyph)), "{glyph:?}");
        }
        assert_ne!(
            glyph_bytes(Glyph::Warning(2)),
            glyph_bytes(Glyph::Warning(5))
        );
    }

    #[test]
    fn directions_fall_on_the_nearest_wind() {
        assert_eq!(compass(0), 0);
        assert_eq!(compass(22), 0);
        assert_eq!(compass(23), 1);
        assert_eq!(compass(90), 2);
        assert_eq!(compass(225), 5);
        assert_eq!(compass(270), 6);
        assert_eq!(compass(337), 7);
        assert_eq!(compass(338), 0);
        assert_eq!(compass(720), 0);
        assert_eq!(WINDS[usize::from(compass(135))], "SE");
    }
}
