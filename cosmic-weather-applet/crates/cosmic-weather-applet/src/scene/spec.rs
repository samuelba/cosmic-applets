//! What the sky is drawn from: the weather of the moment, in round numbers.

use cosmic::iced::Color;
use cosmic_weather_core::{Condition, Intensity, PrecipitationKind};

use crate::model::Model;
use crate::palette::mix;

/// What the sky is drawn from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spec {
    pub condition: Option<Condition>,
    pub night: bool,
    /// How high the sun stands: 1 at noon, 0 at sunrise and sunset, -1 in the middle of the
    /// night.
    pub sun: f32,
    /// From 0 to 1.
    pub cloud_cover: f32,
    /// In km/h.
    pub wind: f32,
    pub precipitation: Option<(PrecipitationKind, Intensity)>,
    /// How far the moon is through its month: 0 at new moon, 0.5 at full moon.
    pub moon: f32,
    /// South of the equator the moon's lit side is the other one.
    pub southern: bool,
    /// What the clouds are shaped from; another day has other clouds.
    pub seed: u32,
}

/// Below this height of the sun the sky has the colours of dawn and dusk.
pub(super) const TWILIGHT: f32 = 0.22;

const DAY: [Color; 2] = [
    Color::from_rgb8(0x25, 0x6F, 0xD0),
    Color::from_rgb8(0x7C, 0xBC, 0xF2),
];
const DUSK: [Color; 2] = [
    Color::from_rgb8(0x34, 0x45, 0x8A),
    Color::from_rgb8(0xF2, 0xA0, 0x6B),
];
const NIGHT: [Color; 2] = [
    Color::from_rgb8(0x07, 0x0C, 0x22),
    Color::from_rgb8(0x1D, 0x2C, 0x58),
];
const GREY_DAY: [Color; 2] = [
    Color::from_rgb8(0x5F, 0x6D, 0x80),
    Color::from_rgb8(0xA3, 0xAF, 0xBD),
];
const GREY_NIGHT: [Color; 2] = [
    Color::from_rgb8(0x12, 0x16, 0x20),
    Color::from_rgb8(0x2B, 0x32, 0x40),
];

impl Spec {
    /// The sky of the moment the model shows; `None` without a forecast.
    pub fn of(model: &Model) -> Option<Self> {
        let moment = model.moment()?;
        let forecast = model.weather.as_ref()?;
        let sun = match (model.demo, forecast.day_at(model.now)) {
            (Some(demo), _) => {
                if demo.night {
                    -0.8
                } else {
                    0.8
                }
            }
            (None, Some(day)) => match (day.sunrise, day.sunset) {
                (Some(sunrise), Some(sunset)) => sun_height(model.now, sunrise, sunset),
                _ => fallback_height(moment.night),
            },
            (None, None) => fallback_height(moment.night),
        };
        let condition = moment.condition;
        let cloud_cover = match (model.demo, moment.cloud_cover, condition) {
            (None, Some(cover), _) => cover,
            (_, _, Some(condition)) => condition.cloud_cover(),
            (_, _, None) => 0.5,
        };
        Some(Self {
            condition,
            night: moment.night,
            sun: rounded(sun, 0.05),
            cloud_cover: rounded(cloud_cover.clamp(0.0, 1.0), 0.05),
            wind: rounded(moment.wind_speed.unwrap_or(8.0).max(0.0), 2.0),
            precipitation: condition.and_then(Condition::precipitation),
            moon: rounded(moon_phase(model.now), 0.01),
            southern: model.location().is_some_and(|place| place.latitude < 0.0),
            seed: u32::try_from(model.now.div_euclid(86_400)).unwrap_or(0),
        })
    }

    pub fn thunder(&self) -> bool {
        self.condition.is_some_and(Condition::thunder)
    }

    pub fn fog(&self) -> bool {
        self.condition == Some(Condition::Fog)
    }

    /// The sky from its top to the horizon.
    pub fn sky(&self) -> [Color; 2] {
        let clear = if self.sun >= TWILIGHT {
            DAY
        } else if self.sun >= 0.0 {
            blend(DUSK, DAY, self.sun / TWILIGHT)
        } else if self.sun >= -TWILIGHT {
            blend(NIGHT, DUSK, (self.sun + TWILIGHT) / TWILIGHT)
        } else {
            NIGHT
        };
        let daylight = ((self.sun + TWILIGHT) / (2.0 * TWILIGHT)).clamp(0.0, 1.0);
        let grey = blend(GREY_NIGHT, GREY_DAY, daylight);
        let heavy = if self.precipitation.is_some() || self.fog() {
            0.95
        } else {
            0.8
        };
        blend(clear, grey, self.cloud_cover.powf(1.3) * heavy)
    }
}

fn blend(a: [Color; 2], b: [Color; 2], amount: f32) -> [Color; 2] {
    [mix(a[0], b[0], amount), mix(a[1], b[1], amount)]
}

/// Rounds to steps, so that the sky is painted anew only when it would look different.
fn rounded(value: f32, step: f32) -> f32 {
    (value / step).round() * step
}

/// How far the moon is through its month at `time`: 0 at new moon, 0.5 at full moon.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
pub fn moon_phase(time: i64) -> f32 {
    /// The new moon of 6 January 2000, 18:14 UTC.
    const NEW_MOON: i64 = 947_182_440;
    const MONTH: f64 = 29.530_588_853 * 86_400.0;
    ((time - NEW_MOON) as f64 / MONTH).rem_euclid(1.0) as f32
}

fn fallback_height(night: bool) -> f32 {
    if night { -0.8 } else { 0.8 }
}

/// How high the sun stands at `time` on a day with this sunrise and sunset.
#[allow(clippy::cast_precision_loss)]
pub fn sun_height(time: i64, sunrise: i64, sunset: i64) -> f32 {
    const DAY_SECONDS: f32 = 86_400.0;
    let daylight = (sunset - sunrise).max(1) as f32;
    let since_sunrise = (time - sunrise) as f32;
    if (0.0..=daylight).contains(&since_sunrise) {
        return (std::f32::consts::PI * since_sunrise / daylight).sin();
    }
    let darkness = (DAY_SECONDS - daylight).max(1.0);
    let since_sunset = if since_sunrise < 0.0 {
        since_sunrise + darkness
    } else {
        since_sunrise - daylight
    };
    -(std::f32::consts::PI * (since_sunset / darkness).clamp(0.0, 1.0)).sin()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::Demo;
    use crate::model::tests::{NOON, model};

    fn luma(color: Color) -> f32 {
        0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
    }

    /// A sky with the sun at this height and this much of it under clouds.
    pub fn spec(sun: f32, cloud_cover: f32) -> Spec {
        Spec {
            condition: None,
            night: sun < 0.0,
            sun,
            cloud_cover,
            wind: 10.0,
            precipitation: None,
            moon: 0.5,
            southern: false,
            seed: 1,
        }
    }

    #[test]
    fn the_sun_rises_to_noon_and_sinks_to_midnight() {
        let (sunrise, sunset) = (8 * 3600, 16 * 3600);
        assert!(sun_height(sunrise, sunrise, sunset).abs() < 1e-3);
        assert!((sun_height(12 * 3600, sunrise, sunset) - 1.0).abs() < 1e-3);
        assert!(sun_height(sunset, sunrise, sunset).abs() < 1e-3);
        assert!((sun_height(24 * 3600, sunrise, sunset) + 1.0).abs() < 1e-3);
        assert!((sun_height(0, sunrise, sunset) + 1.0).abs() < 1e-3);
        assert!(sun_height(7 * 3600, sunrise, sunset) < 0.0);
        assert!(sun_height(7 * 3600, sunrise, sunset) > sun_height(4 * 3600, sunrise, sunset));
    }

    #[test]
    fn the_sky_is_blue_by_day_dark_by_night_and_warm_in_between() {
        let [top, horizon] = spec(1.0, 0.0).sky();
        assert!(top.b > top.r && luma(horizon) > luma(top));
        let [night_top, _] = spec(-1.0, 0.0).sky();
        assert!(luma(night_top) < 0.05);
        let [_, dusk] = spec(0.0, 0.0).sky();
        assert!(dusk.r > dusk.b, "the horizon glows at sunset");
        let lumas: Vec<f32> = [-1.0, -0.2, -0.1, 0.0, 0.1, 0.2, 1.0]
            .into_iter()
            .map(|sun| luma(spec(sun, 0.0).sky()[1]))
            .collect();
        assert!(lumas.windows(2).all(|pair| pair[0] <= pair[1] + 1e-4));
    }

    #[test]
    fn clouds_take_the_colour_out_of_the_sky() {
        let saturation = |color: Color| {
            let high = color.r.max(color.g).max(color.b);
            let low = color.r.min(color.g).min(color.b);
            high - low
        };
        let clear = saturation(spec(1.0, 0.0).sky()[0]);
        let half = saturation(spec(1.0, 0.5).sky()[0]);
        let overcast = saturation(spec(1.0, 1.0).sky()[0]);
        assert!(clear > half && half > overcast);
    }

    #[test]
    fn the_moon_is_full_half_a_month_after_it_is_new() {
        // The full moon of 24 December 2026, 01:28 UTC.
        let full = 1_798_075_680;
        assert!(
            (moon_phase(full) - 0.5).abs() < 0.03,
            "{}",
            moon_phase(full)
        );
        let new = full + 1_275_721;
        assert!(moon_phase(new) < 0.03 || moon_phase(new) > 0.97);
        assert!((0.0..1.0).contains(&moon_phase(-5)));
    }

    #[test]
    fn the_spec_is_in_round_numbers_and_stays_the_same_for_a_while() {
        let mut model = model();
        let now = Spec::of(&model).unwrap();
        model.now += 120;
        assert_eq!(Spec::of(&model).unwrap(), now);
        assert!((now.sun * 20.0 - (now.sun * 20.0).round()).abs() < 1e-3);
        assert!(!now.southern && now.seed == u32::try_from(NOON / 86_400).unwrap());
    }

    #[test]
    fn the_spec_follows_the_moment() {
        let mut model = model();
        let now = Spec::of(&model).unwrap();
        assert_eq!(now.condition, Some(Condition::MostlyClear));
        assert!(now.sun > 0.5 && !now.night && now.precipitation.is_none());
        assert!((now.wind - 12.0).abs() < 1e-3);

        model.demo = Demo::parse("thunderstorm,night");
        let storm = Spec::of(&model).unwrap();
        assert!(storm.thunder() && !storm.fog() && storm.night && storm.sun < 0.0);
        assert_eq!(
            storm.precipitation,
            Some((PrecipitationKind::Rain, Intensity::Heavy))
        );
        assert!(storm.cloud_cover > 0.9);

        model.now = NOON + 9 * 3600;
        model.demo = None;
        assert!(Spec::of(&model).unwrap().sun < 0.0);
        model.set_weather(None);
        assert!(Spec::of(&model).is_none());
    }
}
