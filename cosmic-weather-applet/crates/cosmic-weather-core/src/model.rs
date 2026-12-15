//! A forecast: what holds now, hour by hour and day by day, in °C, km/h and mm.

use serde::{Deserialize, Serialize};

use crate::{Condition, HOUR, UnixTime};

/// Who made a forecast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    /// `MeteoSwiss`'s local forecast, as its app and website show it.
    MeteoSwiss,
    /// `MeteoSwiss`'s ICON-CH model through Open-Meteo, when the local forecast cannot be had.
    MeteoSwissModel,
    /// Open-Meteo's pick of the national weather services' models.
    OpenMeteo,
}

impl Source {
    /// The credit the source asks for.
    pub fn credit(self) -> &'static str {
        match self {
            Self::MeteoSwiss => "Source: MeteoSwiss",
            Self::MeteoSwissModel => "MeteoSwiss ICON-CH by Open-Meteo.com",
            Self::OpenMeteo => "Weather data by Open-Meteo.com",
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Self::MeteoSwiss => "https://www.meteoswiss.admin.ch/",
            Self::MeteoSwissModel | Self::OpenMeteo => "https://open-meteo.com/",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    pub source: Source,
    pub fetched_at: UnixTime,
    /// Until when the source says it has nothing newer.
    pub valid_until: Option<UnixTime>,
    /// The IANA time zone of the place.
    pub timezone: String,
    /// What was measured or nowcast last.
    pub current: Option<Current>,
    /// In order of time, without gaps a chart would have to bridge.
    pub hours: Vec<Hour>,
    /// In order of time, today first.
    pub days: Vec<Day>,
    pub warnings: Vec<Warning>,
    /// Why this is not the forecast of the source the place usually gets.
    pub fallback: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Current {
    pub time: UnixTime,
    pub temperature: f32,
    pub condition: Option<Condition>,
    pub night: bool,
    pub apparent: Option<f32>,
    /// In percent.
    pub humidity: Option<f32>,
    pub wind_speed: Option<f32>,
    /// Where the wind comes from, in degrees clockwise from north.
    pub wind_direction: Option<f32>,
    pub gusts: Option<f32>,
    /// In mm/h.
    pub precipitation: Option<f32>,
    /// From 0 to 1.
    pub cloud_cover: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Hour {
    /// When the hour begins.
    pub time: UnixTime,
    pub temperature: f32,
    /// The range the temperature most likely stays in.
    pub temperature_range: Option<(f32, f32)>,
    pub apparent: Option<f32>,
    /// What falls in the hour, in mm.
    pub precipitation: f32,
    /// The range the amount most likely stays in.
    pub precipitation_range: Option<(f32, f32)>,
    /// In percent.
    pub precipitation_probability: Option<u8>,
    pub condition: Option<Condition>,
    pub night: bool,
    pub wind_speed: Option<f32>,
    pub wind_direction: Option<f32>,
    pub gusts: Option<f32>,
    /// How many of the hour's minutes the sun shines.
    pub sunshine_minutes: Option<f32>,
    pub humidity: Option<f32>,
    pub uv: Option<f32>,
    pub cloud_cover: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Day {
    /// Midnight at the place.
    pub start: UnixTime,
    pub condition: Option<Condition>,
    pub low: f32,
    pub high: f32,
    /// In mm.
    pub precipitation: f32,
    pub precipitation_range: Option<(f32, f32)>,
    pub precipitation_probability: Option<u8>,
    pub sunrise: Option<UnixTime>,
    pub sunset: Option<UnixTime>,
    pub sunshine_hours: Option<f32>,
    pub uv_max: Option<f32>,
    pub wind_max: Option<f32>,
    pub gust_max: Option<f32>,
    pub wind_direction: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WarningKind {
    Wind,
    Thunderstorm,
    Rain,
    Snow,
    SlipperyRoads,
    Frost,
    Thaw,
    Heat,
    Avalanches,
    Earthquake,
    ForestFire,
    Flood,
    Drought,
    Other,
}

impl WarningKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wind => "Wind",
            Self::Thunderstorm => "Thunderstorms",
            Self::Rain => "Rain",
            Self::Snow => "Snow",
            Self::SlipperyRoads => "Slippery roads",
            Self::Frost => "Frost",
            Self::Thaw => "Thaw",
            Self::Heat => "Heat",
            Self::Avalanches => "Avalanches",
            Self::Earthquake => "Earthquake",
            Self::ForestFire => "Forest fire",
            Self::Flood => "Flood",
            Self::Drought => "Drought",
            Self::Other => "Natural hazard",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    pub kind: WarningKind,
    /// The danger level of the Swiss authorities, from 1 (none or little) to 5 (very high).
    pub level: u8,
    pub text: String,
    pub valid_from: Option<UnixTime>,
    pub valid_to: Option<UnixTime>,
    /// Not in force yet: an early notice of what may come.
    pub outlook: bool,
    /// Where to read more.
    pub url: Option<String>,
}

impl Warning {
    /// The level in words, as the Swiss authorities name it.
    pub fn level_label(&self) -> &'static str {
        match self.level {
            0 | 1 => "No or minor danger",
            2 => "Moderate danger",
            3 => "Significant danger",
            4 => "Severe danger",
            _ => "Very severe danger",
        }
    }

    /// E.g. `Avalanches: significant danger`.
    pub fn title(&self) -> String {
        format!(
            "{}: {}",
            self.kind.label(),
            self.level_label().to_lowercase()
        )
    }
}

/// What holds at one moment, from the last measurement when it is recent and from the
/// forecast's hour otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    pub temperature: f32,
    pub condition: Option<Condition>,
    pub night: bool,
    pub apparent: Option<f32>,
    pub humidity: Option<f32>,
    pub wind_speed: Option<f32>,
    pub wind_direction: Option<f32>,
    pub gusts: Option<f32>,
    /// In mm/h.
    pub precipitation: Option<f32>,
    pub cloud_cover: Option<f32>,
    pub uv: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SunEventKind {
    Sunrise,
    Sunset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SunEvent {
    pub kind: SunEventKind,
    pub time: UnixTime,
}

/// A measurement older than this no longer says what holds now.
const CURRENT_MAX_AGE: UnixTime = 90 * 60;

impl Forecast {
    /// A forecast that says nothing yet.
    pub fn empty(source: Source, fetched_at: UnixTime, timezone: &str) -> Self {
        Self {
            source,
            fetched_at,
            valid_until: None,
            timezone: timezone.to_owned(),
            current: None,
            hours: Vec::new(),
            days: Vec::new(),
            warnings: Vec::new(),
            fallback: None,
        }
    }

    /// The hour that holds `time`.
    pub fn hour_at(&self, time: UnixTime) -> Option<&Hour> {
        self.hours
            .iter()
            .rev()
            .find(|hour| hour.time <= time)
            .filter(|hour| time < hour.time + HOUR)
    }

    /// Which day holds `time`.
    pub fn day_index_at(&self, time: UnixTime) -> Option<usize> {
        let index = self.days.iter().rposition(|day| day.start <= time)?;
        (time < self.day_end(index)).then_some(index)
    }

    pub fn day_at(&self, time: UnixTime) -> Option<&Day> {
        self.day_index_at(time).map(|index| &self.days[index])
    }

    /// When a day ends: when the next begins, or a day after its start for the last one.
    fn day_end(&self, index: usize) -> UnixTime {
        self.days.get(index + 1).map_or_else(
            || self.days.get(index).map_or(0, |day| day.start + 25 * HOUR),
            |next| next.start,
        )
    }

    /// The hours of a day, in order.
    pub fn day_hours(&self, index: usize) -> &[Hour] {
        let Some(day) = self.days.get(index) else {
            return &[];
        };
        let end = self.day_end(index).min(day.start + 25 * HOUR);
        let first = self.hours.partition_point(|hour| hour.time < day.start);
        let last = self.hours.partition_point(|hour| hour.time < end);
        &self.hours[first..last]
    }

    /// Whether the sun is down at `time`, by the day's sunrise and sunset when they are known.
    pub fn is_night(&self, time: UnixTime) -> bool {
        if let Some(Day {
            sunrise: Some(sunrise),
            sunset: Some(sunset),
            ..
        }) = self.day_at(time)
        {
            return time < *sunrise || time >= *sunset;
        }
        self.hour_at(time).map_or_else(
            || self.current.is_some_and(|current| current.night),
            |hour| hour.night,
        )
    }

    /// What holds at `time`; `None` when the forecast does not reach that far.
    pub fn moment(&self, time: UnixTime) -> Option<Moment> {
        let hour = self.hour_at(time);
        let current = self
            .current
            .filter(|current| (time - current.time).abs() <= CURRENT_MAX_AGE);
        if hour.is_none() && current.is_none() {
            return None;
        }
        Some(Moment {
            temperature: current
                .map(|current| current.temperature)
                .or(hour.map(|hour| hour.temperature))?,
            condition: current
                .and_then(|current| current.condition)
                .or(hour.and_then(|hour| hour.condition)),
            night: self.is_night(time),
            apparent: current
                .and_then(|current| current.apparent)
                .or(hour.and_then(|hour| hour.apparent)),
            humidity: current
                .and_then(|current| current.humidity)
                .or(hour.and_then(|hour| hour.humidity)),
            wind_speed: current
                .and_then(|current| current.wind_speed)
                .or(hour.and_then(|hour| hour.wind_speed)),
            wind_direction: current
                .and_then(|current| current.wind_direction)
                .or(hour.and_then(|hour| hour.wind_direction)),
            gusts: current
                .and_then(|current| current.gusts)
                .or(hour.and_then(|hour| hour.gusts)),
            precipitation: current
                .and_then(|current| current.precipitation)
                .or(hour.map(|hour| hour.precipitation)),
            cloud_cover: current
                .and_then(|current| current.cloud_cover)
                .or(hour.and_then(|hour| hour.cloud_cover)),
            uv: hour.and_then(|hour| hour.uv),
        })
    }

    /// The next sunrise or sunset after `time`.
    pub fn next_sun_event(&self, time: UnixTime) -> Option<SunEvent> {
        self.days
            .iter()
            .flat_map(|day| {
                [
                    (day.sunrise, SunEventKind::Sunrise),
                    (day.sunset, SunEventKind::Sunset),
                ]
            })
            .filter_map(|(at, kind)| Some(SunEvent { kind, time: at? }))
            .filter(|event| event.time > time)
            .min_by_key(|event| event.time)
    }

    /// The highest chance of rain or snow in the hour that holds `time` and those after it,
    /// `hours` of them in all, in percent.
    pub fn precipitation_probability(&self, time: UnixTime, hours: u32) -> Option<u8> {
        let end = time + UnixTime::from(hours.max(1)) * HOUR;
        self.hours
            .iter()
            .filter(|hour| hour.time + HOUR > time && hour.time < end)
            .filter_map(|hour| hour.precipitation_probability)
            .max()
    }

    /// The lowest low and the highest high of all days, for showing each day's range against.
    pub fn temperature_span(&self) -> Option<(f32, f32)> {
        let first = self.days.first()?;
        Some(
            self.days
                .iter()
                .fold((first.low, first.high), |(low, high), day| {
                    (low.min(day.low), high.max(day.high))
                }),
        )
    }

    /// The warnings that are not over at `time`, the gravest first.
    pub fn warnings_at(&self, time: UnixTime) -> Vec<&Warning> {
        let mut warnings: Vec<_> = self
            .warnings
            .iter()
            .filter(|warning| warning.valid_to.is_none_or(|until| until > time))
            .collect();
        warnings.sort_by_key(|warning| (warning.outlook, std::cmp::Reverse(warning.level)));
        warnings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIDNIGHT: UnixTime = 1_797_289_200;

    fn at(hours: i64, minutes: i64) -> UnixTime {
        MIDNIGHT + hours * HOUR + minutes * 60
    }

    /// Three days of hours, each a degree warmer than its hour of the day, and two days.
    fn forecast() -> Forecast {
        let hours = (0..72u8)
            .map(|index| Hour {
                time: at(i64::from(index), 0),
                temperature: f32::from(index % 24),
                precipitation: 0.5,
                precipitation_probability: Some(index),
                condition: Some(Condition::Rain),
                night: index % 24 < 8 || index % 24 >= 17,
                wind_speed: Some(10.0),
                uv: Some(1.0),
                ..Hour::default()
            })
            .collect();
        let day = |index: i64, low: f32, high: f32| Day {
            start: at(24 * index, 0),
            low,
            high,
            sunrise: Some(at(24 * index + 8, 6)),
            sunset: Some(at(24 * index + 16, 35)),
            ..Day::default()
        };
        Forecast {
            hours,
            days: vec![day(0, 3.0, 11.0), day(1, -2.0, 6.0)],
            ..Forecast::empty(Source::MeteoSwiss, at(16, 0), "Europe/Zurich")
        }
    }

    fn current(time: UnixTime) -> Current {
        Current {
            time,
            temperature: 10.7,
            condition: Some(Condition::Clear),
            night: false,
            apparent: None,
            humidity: Some(70.0),
            wind_speed: None,
            wind_direction: None,
            gusts: None,
            precipitation: None,
            cloud_cover: None,
        }
    }

    #[test]
    fn hours_and_days_are_found_by_time() {
        let forecast = forecast();
        assert_eq!(forecast.hour_at(at(16, 15)).unwrap().time, at(16, 0));
        assert_eq!(forecast.hour_at(at(0, 0)).unwrap().time, at(0, 0));
        assert_eq!(forecast.hour_at(at(-1, 59)), None);
        assert_eq!(forecast.hour_at(at(72, 0)), None);
        assert_eq!(forecast.day_index_at(at(16, 15)), Some(0));
        assert_eq!(forecast.day_index_at(at(24, 0)), Some(1));
        assert_eq!(forecast.day_index_at(at(-1, 0)), None);
        assert_eq!(forecast.day_index_at(at(48 + 2, 0)), None);
        assert_eq!(forecast.day_at(at(30, 0)).unwrap().low, -2.0);
        assert_eq!(forecast.day_hours(0).len(), 24);
        assert_eq!(forecast.day_hours(1).first().unwrap().time, at(24, 0));
        assert_eq!(forecast.day_hours(1).len(), 25);
        assert!(forecast.day_hours(2).is_empty());
    }

    #[test]
    fn night_follows_the_sun_when_its_times_are_known() {
        let mut forecast = forecast();
        assert!(forecast.is_night(at(8, 5)));
        assert!(!forecast.is_night(at(8, 6)));
        assert!(!forecast.is_night(at(16, 34)));
        assert!(forecast.is_night(at(16, 35)));
        // Beyond the days, the hours say.
        assert!(!forecast.is_night(at(48 + 12, 0)));
        assert!(forecast.is_night(at(48 + 20, 0)));
        forecast.days.clear();
        forecast.hours.clear();
        assert!(!forecast.is_night(at(20, 0)));
        forecast.current = Some(Current {
            night: true,
            ..current(at(20, 0))
        });
        assert!(forecast.is_night(at(20, 0)));
    }

    #[test]
    fn now_is_the_measurement_while_it_is_fresh() {
        let mut forecast = forecast();
        let from_hours = forecast.moment(at(16, 15)).unwrap();
        assert_eq!(from_hours.temperature, 16.0);
        assert_eq!(from_hours.condition, Some(Condition::Rain));
        assert_eq!(from_hours.precipitation, Some(0.5));
        assert_eq!(from_hours.uv, Some(1.0));
        assert!(!from_hours.night);

        forecast.current = Some(current(at(16, 0)));
        let measured = forecast.moment(at(16, 15)).unwrap();
        assert_eq!(measured.temperature, 10.7);
        assert_eq!(measured.condition, Some(Condition::Clear));
        assert_eq!(measured.humidity, Some(70.0));
        assert_eq!(measured.wind_speed, Some(10.0), "the hour fills the gaps");

        let stale = forecast.moment(at(19, 0)).unwrap();
        assert_eq!(stale.temperature, 19.0);
        assert!(stale.night);
        assert_eq!(forecast.moment(at(100, 0)), None);

        forecast.hours.clear();
        assert_eq!(forecast.moment(at(16, 15)).unwrap().temperature, 10.7);
        assert_eq!(forecast.moment(at(19, 0)), None);
    }

    #[test]
    fn the_next_sun_event_is_a_set_by_day_and_a_rise_by_night() {
        let forecast = forecast();
        let event = |time| forecast.next_sun_event(time).unwrap();
        assert_eq!(
            event(at(7, 0)),
            SunEvent {
                kind: SunEventKind::Sunrise,
                time: at(8, 6)
            }
        );
        assert_eq!(event(at(12, 0)).kind, SunEventKind::Sunset);
        assert_eq!(event(at(12, 0)).time, at(16, 35));
        assert_eq!(event(at(16, 35)).kind, SunEventKind::Sunrise);
        assert_eq!(event(at(16, 35)).time, at(24 + 8, 6));
        assert_eq!(forecast.next_sun_event(at(48, 0)), None);
    }

    #[test]
    fn the_chance_of_rain_is_the_highest_of_the_coming_hours() {
        let mut forecast = forecast();
        assert_eq!(forecast.precipitation_probability(at(16, 15), 3), Some(19));
        assert_eq!(forecast.precipitation_probability(at(16, 0), 3), Some(18));
        assert_eq!(forecast.precipitation_probability(at(16, 15), 0), Some(17));
        assert_eq!(forecast.precipitation_probability(at(200, 0), 3), None);
        for hour in &mut forecast.hours {
            hour.precipitation_probability = None;
        }
        assert_eq!(forecast.precipitation_probability(at(16, 15), 3), None);
    }

    #[test]
    fn the_span_covers_every_day() {
        let mut forecast = forecast();
        assert_eq!(forecast.temperature_span(), Some((-2.0, 11.0)));
        forecast.days.clear();
        assert_eq!(forecast.temperature_span(), None);
    }

    #[test]
    fn warnings_in_force_come_gravest_first() {
        let warning = |kind, level, valid_to, outlook| Warning {
            kind,
            level,
            text: String::new(),
            valid_from: None,
            valid_to,
            outlook,
            url: None,
        };
        let mut forecast = forecast();
        forecast.warnings = vec![
            warning(WarningKind::Wind, 2, Some(at(20, 0)), false),
            warning(WarningKind::Snow, 4, Some(at(10, 0)), false),
            warning(WarningKind::Flood, 5, None, true),
            warning(WarningKind::Avalanches, 3, None, false),
        ];
        let kinds: Vec<_> = forecast
            .warnings_at(at(16, 0))
            .iter()
            .map(|warning| warning.kind)
            .collect();
        assert_eq!(
            kinds,
            [
                WarningKind::Avalanches,
                WarningKind::Wind,
                WarningKind::Flood
            ]
        );
        assert_eq!(
            forecast.warnings[3].title(),
            "Avalanches: significant danger"
        );
        let levels: Vec<_> = (0..=6)
            .map(|level| warning(WarningKind::Other, level, None, false).level_label())
            .collect();
        assert_eq!(levels[1], levels[0]);
        assert_eq!(levels[5], levels[6]);
        assert_eq!(levels[2], "Moderate danger");
        assert_eq!(levels[4], "Severe danger");
    }

    #[test]
    fn sources_are_credited_and_kinds_named() {
        for source in [
            Source::MeteoSwiss,
            Source::MeteoSwissModel,
            Source::OpenMeteo,
        ] {
            assert!(source.url().starts_with("https://"));
            assert!(!source.credit().is_empty());
        }
        assert!(Source::OpenMeteo.credit().contains("Open-Meteo.com"));
        let kinds = [
            WarningKind::Wind,
            WarningKind::Thunderstorm,
            WarningKind::Rain,
            WarningKind::Snow,
            WarningKind::SlipperyRoads,
            WarningKind::Frost,
            WarningKind::Thaw,
            WarningKind::Heat,
            WarningKind::Avalanches,
            WarningKind::Earthquake,
            WarningKind::ForestFire,
            WarningKind::Flood,
            WarningKind::Drought,
            WarningKind::Other,
        ];
        let labels: std::collections::HashSet<_> = kinds.iter().map(|kind| kind.label()).collect();
        assert_eq!(labels.len(), kinds.len());
    }

    #[test]
    fn a_forecast_survives_the_cache() {
        let mut forecast = forecast();
        forecast.current = Some(current(at(16, 0)));
        let json = serde_json::to_string(&forecast).unwrap();
        assert_eq!(serde_json::from_str::<Forecast>(&json).unwrap(), forecast);
    }
}
