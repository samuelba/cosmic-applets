//! The units the forecast is shown in. The model itself is in °C, km/h and mm.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpeedUnit {
    #[default]
    Kmh,
    Ms,
    Mph,
    Knots,
    Beaufort,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PrecipitationUnit {
    #[default]
    Millimetres,
    Inches,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Units {
    pub temperature: TemperatureUnit,
    pub speed: SpeedUnit,
    pub precipitation: PrecipitationUnit,
}

impl TemperatureUnit {
    pub const ALL: [Self; 2] = [Self::Celsius, Self::Fahrenheit];

    pub fn label(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }

    pub fn convert(self, celsius: f32) -> f32 {
        match self {
            Self::Celsius => celsius,
            Self::Fahrenheit => celsius * 9.0 / 5.0 + 32.0,
        }
    }
}

impl SpeedUnit {
    pub const ALL: [Self; 5] = [Self::Kmh, Self::Ms, Self::Mph, Self::Knots, Self::Beaufort];

    pub fn label(self) -> &'static str {
        match self {
            Self::Kmh => "km/h",
            Self::Ms => "m/s",
            Self::Mph => "mph",
            Self::Knots => "kn",
            Self::Beaufort => "Bft",
        }
    }

    pub fn convert(self, kmh: f32) -> f32 {
        match self {
            Self::Kmh => kmh,
            Self::Ms => kmh / 3.6,
            Self::Mph => kmh / 1.609_344,
            Self::Knots => kmh / 1.852,
            Self::Beaufort => beaufort(kmh),
        }
    }
}

/// The Beaufort number of a wind: the first step of the scale it does not pass.
fn beaufort(kmh: f32) -> f32 {
    const UPPER: [f32; 12] = [
        1.0, 5.0, 11.0, 19.0, 28.0, 38.0, 49.0, 61.0, 74.0, 88.0, 102.0, 117.0,
    ];
    let number = UPPER.iter().take_while(|upper| kmh > **upper).count();
    f32::from(u8::try_from(number).unwrap_or(12))
}

impl PrecipitationUnit {
    pub const ALL: [Self; 2] = [Self::Millimetres, Self::Inches];

    pub fn label(self) -> &'static str {
        match self {
            Self::Millimetres => "mm",
            Self::Inches => "in",
        }
    }

    pub fn convert(self, millimetres: f32) -> f32 {
        match self {
            Self::Millimetres => millimetres,
            Self::Inches => millimetres / 25.4,
        }
    }
}

impl Units {
    /// The units most people of a country use.
    pub fn of_country(country_code: &str) -> Self {
        match country_code {
            "US" | "LR" | "MM" => Self {
                temperature: TemperatureUnit::Fahrenheit,
                speed: SpeedUnit::Mph,
                precipitation: PrecipitationUnit::Inches,
            },
            "GB" => Self {
                speed: SpeedUnit::Mph,
                ..Self::default()
            },
            _ => Self::default(),
        }
    }

    /// A temperature as a whole number of degrees, e.g. `11°`.
    pub fn temperature(self, celsius: f32) -> String {
        format!("{}°", whole(self.temperature.convert(celsius)))
    }

    /// A wind speed with its unit, e.g. `12 km/h` or `Bft 3`.
    pub fn speed(self, kmh: f32) -> String {
        let value = self.speed_number(kmh);
        match self.speed {
            SpeedUnit::Beaufort => format!("Bft {value}"),
            unit => format!("{value} {}", unit.label()),
        }
    }

    /// A wind speed as a whole number without its unit, for where there is no room for one.
    pub fn speed_number(self, kmh: f32) -> String {
        whole(self.speed.convert(kmh)).to_string()
    }

    /// An amount of rain or melted snow with its unit, e.g. `1.2 mm`.
    pub fn precipitation(self, millimetres: f32) -> String {
        let value = self.precipitation.convert(millimetres);
        match self.precipitation {
            PrecipitationUnit::Millimetres if value >= 10.0 => format!("{} mm", whole(value)),
            PrecipitationUnit::Millimetres => format!("{value:.1} mm"),
            PrecipitationUnit::Inches => format!("{value:.2} in"),
        }
    }
}

/// The nearest whole number, without the minus sign a small negative would leave on a zero.
#[allow(clippy::cast_possible_truncation)]
fn whole(value: f32) -> i32 {
    value.round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperatures_round_to_whole_degrees() {
        let metric = Units::default();
        assert_eq!(metric.temperature(10.6), "11°");
        assert_eq!(metric.temperature(-0.4), "0°");
        assert_eq!(metric.temperature(-3.5), "-4°");
        let imperial = Units::of_country("US");
        assert_eq!(imperial.temperature(0.0), "32°");
        assert_eq!(imperial.temperature(37.0), "99°");
    }

    #[test]
    fn wind_is_shown_in_the_chosen_unit() {
        let with = |speed| Units {
            speed,
            ..Units::default()
        };
        assert_eq!(with(SpeedUnit::Kmh).speed(36.0), "36 km/h");
        assert_eq!(with(SpeedUnit::Ms).speed(36.0), "10 m/s");
        assert_eq!(with(SpeedUnit::Mph).speed(36.0), "22 mph");
        assert_eq!(with(SpeedUnit::Knots).speed(36.0), "19 kn");
        assert_eq!(with(SpeedUnit::Beaufort).speed(36.0), "Bft 5");
        assert_eq!(with(SpeedUnit::Beaufort).speed(0.5), "Bft 0");
        assert_eq!(with(SpeedUnit::Beaufort).speed(5.0), "Bft 1");
        assert_eq!(with(SpeedUnit::Beaufort).speed(118.0), "Bft 12");
        assert_eq!(with(SpeedUnit::Beaufort).speed(400.0), "Bft 12");
        assert_eq!(with(SpeedUnit::Kmh).speed_number(3.6), "4");
        assert_eq!(with(SpeedUnit::Knots).speed_number(36.0), "19");
        assert_eq!(with(SpeedUnit::Beaufort).speed_number(36.0), "5");
    }

    #[test]
    fn precipitation_keeps_the_digits_that_matter() {
        let metric = Units::default();
        assert_eq!(metric.precipitation(0.0), "0.0 mm");
        assert_eq!(metric.precipitation(1.25), "1.2 mm");
        assert_eq!(metric.precipitation(26.3), "26 mm");
        assert_eq!(Units::of_country("US").precipitation(25.4), "1.00 in");
    }

    #[test]
    fn countries_get_their_usual_units() {
        assert_eq!(Units::of_country("CH"), Units::default());
        assert_eq!(Units::of_country("GB").speed, SpeedUnit::Mph);
        assert_eq!(
            Units::of_country("GB").temperature,
            TemperatureUnit::Celsius
        );
        for unit in SpeedUnit::ALL {
            assert!(!unit.label().is_empty());
        }
        assert_eq!(
            TemperatureUnit::ALL.map(TemperatureUnit::label),
            ["°C", "°F"]
        );
        assert_eq!(
            PrecipitationUnit::ALL.map(PrecipitationUnit::label),
            ["mm", "in"]
        );
    }
}
