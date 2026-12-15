//! Reading Open-Meteo's forecast.

use cosmic_weather_core::{Current, Day, Error, Forecast, Hour, Source, UnixTime};
use serde::Deserialize;

use crate::{SERVICE, wmo};

type Series = Vec<Option<f32>>;

#[derive(Debug, Deserialize)]
struct Answer {
    timezone: Option<String>,
    current: Option<RawCurrent>,
    hourly: Option<Hourly>,
    daily: Option<Daily>,
}

#[derive(Debug, Deserialize)]
struct RawCurrent {
    time: UnixTime,
    temperature_2m: Option<f32>,
    apparent_temperature: Option<f32>,
    relative_humidity_2m: Option<f32>,
    is_day: Option<f32>,
    weather_code: Option<f32>,
    cloud_cover: Option<f32>,
    wind_speed_10m: Option<f32>,
    wind_direction_10m: Option<f32>,
    wind_gusts_10m: Option<f32>,
    precipitation: Option<f32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Hourly {
    time: Vec<UnixTime>,
    temperature_2m: Series,
    apparent_temperature: Series,
    precipitation: Series,
    precipitation_probability: Series,
    weather_code: Series,
    cloud_cover: Series,
    wind_speed_10m: Series,
    wind_direction_10m: Series,
    wind_gusts_10m: Series,
    is_day: Series,
    /// In seconds of the hour.
    sunshine_duration: Series,
    relative_humidity_2m: Series,
    uv_index: Series,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Daily {
    time: Vec<UnixTime>,
    weather_code: Series,
    temperature_2m_max: Series,
    temperature_2m_min: Series,
    precipitation_sum: Series,
    precipitation_probability_max: Series,
    sunrise: Vec<Option<UnixTime>>,
    sunset: Vec<Option<UnixTime>>,
    /// In seconds of the day.
    sunshine_duration: Series,
    uv_index_max: Series,
    wind_speed_10m_max: Series,
    wind_gusts_10m_max: Series,
    wind_direction_10m_dominant: Series,
}

fn value(series: &[Option<f32>], index: usize) -> Option<f32> {
    series
        .get(index)
        .copied()
        .flatten()
        .filter(|value| value.is_finite())
}

/// A share of 0 to 1 from percent.
fn share(percent: Option<f32>) -> Option<f32> {
    percent.map(|percent| (percent / 100.0).clamp(0.0, 1.0))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn percent(value: f32) -> u8 {
    value.round().clamp(0.0, 100.0) as u8
}

/// A weather code, which comes as a number like every other value.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn code(value: Option<f32>) -> Option<u8> {
    value
        .filter(|code| (0.0..=255.0).contains(code))
        .map(|code| code as u8)
}

impl Hourly {
    /// The hours that have a temperature. A model that ends early leaves the rest empty.
    fn hours(&self) -> Vec<Hour> {
        self.time
            .iter()
            .enumerate()
            .skip_while(|(index, _)| value(&self.temperature_2m, *index).is_none())
            .map_while(|(index, time)| {
                let cloud_cover = share(value(&self.cloud_cover, index));
                Some(Hour {
                    time: *time,
                    temperature: value(&self.temperature_2m, index)?,
                    temperature_range: None,
                    apparent: value(&self.apparent_temperature, index),
                    precipitation: value(&self.precipitation, index).unwrap_or(0.0),
                    precipitation_range: None,
                    precipitation_probability: value(&self.precipitation_probability, index)
                        .map(percent),
                    condition: code(value(&self.weather_code, index))
                        .and_then(|code| wmo::condition(code, cloud_cover)),
                    night: value(&self.is_day, index).is_some_and(|day| day < 0.5),
                    wind_speed: value(&self.wind_speed_10m, index),
                    wind_direction: value(&self.wind_direction_10m, index),
                    gusts: value(&self.wind_gusts_10m, index),
                    sunshine_minutes: value(&self.sunshine_duration, index)
                        .map(|seconds| seconds / 60.0),
                    humidity: value(&self.relative_humidity_2m, index),
                    uv: value(&self.uv_index, index),
                    cloud_cover,
                })
            })
            .collect()
    }
}

impl Daily {
    /// The days that have both a low and a high.
    fn days(&self) -> Vec<Day> {
        self.time
            .iter()
            .enumerate()
            .filter_map(|(index, start)| {
                Some(Day {
                    start: *start,
                    condition: code(value(&self.weather_code, index))
                        .and_then(|code| wmo::condition(code, None)),
                    low: value(&self.temperature_2m_min, index)?,
                    high: value(&self.temperature_2m_max, index)?,
                    precipitation: value(&self.precipitation_sum, index).unwrap_or(0.0),
                    precipitation_range: None,
                    precipitation_probability: value(&self.precipitation_probability_max, index)
                        .map(percent),
                    sunrise: self.sunrise.get(index).copied().flatten(),
                    sunset: self.sunset.get(index).copied().flatten(),
                    sunshine_hours: value(&self.sunshine_duration, index)
                        .map(|seconds| seconds / 3600.0),
                    uv_max: value(&self.uv_index_max, index),
                    wind_max: value(&self.wind_speed_10m_max, index),
                    gust_max: value(&self.wind_gusts_10m_max, index),
                    wind_direction: value(&self.wind_direction_10m_dominant, index),
                })
            })
            .collect()
    }
}

/// Reads Open-Meteo's answer. `fetched_at` is now; `source` says which of its models was asked.
pub fn parse(json: &[u8], fetched_at: UnixTime, source: Source) -> Result<Forecast, Error> {
    let answer: Answer =
        serde_json::from_slice(json).map_err(|error| Error::parse(SERVICE, error))?;
    let hours = answer.hourly.unwrap_or_default().hours();
    if hours.is_empty() {
        return Err(Error::parse(SERVICE, "it has no hourly forecast"));
    }
    let current = answer.current.and_then(|current| {
        let cloud_cover = share(current.cloud_cover);
        Some(Current {
            time: current.time,
            temperature: current.temperature_2m?,
            condition: code(current.weather_code)
                .and_then(|code| wmo::condition(code, cloud_cover)),
            night: current.is_day.is_some_and(|day| day < 0.5),
            apparent: current.apparent_temperature,
            humidity: current.relative_humidity_2m,
            wind_speed: current.wind_speed_10m,
            wind_direction: current.wind_direction_10m,
            gusts: current.wind_gusts_10m,
            precipitation: current.precipitation,
            cloud_cover,
        })
    });
    Ok(Forecast {
        current,
        hours,
        days: answer.daily.unwrap_or_default().days(),
        ..Forecast::empty(
            source,
            fetched_at,
            answer.timezone.as_deref().unwrap_or_default(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_within_their_bounds() {
        assert_eq!(value(&[Some(1.0), None, Some(f32::NAN)], 0), Some(1.0));
        assert_eq!(value(&[Some(1.0), None, Some(f32::NAN)], 1), None);
        assert_eq!(value(&[Some(1.0), None, Some(f32::NAN)], 2), None);
        assert_eq!(value(&[], 0), None);
        assert_eq!(share(Some(46.0)), Some(0.46));
        assert_eq!(share(Some(140.0)), Some(1.0));
        assert_eq!(share(None), None);
        assert_eq!(percent(84.6), 85);
        assert_eq!(code(Some(63.0)), Some(63));
        assert_eq!(code(Some(-1.0)), None);
        assert_eq!(code(Some(1000.0)), None);
    }

    #[test]
    fn hours_without_a_temperature_are_left_out_at_both_ends() {
        let hourly = Hourly {
            time: vec![0, 3600, 7200, 10800],
            temperature_2m: vec![None, Some(1.0), Some(2.0), None],
            weather_code: vec![None, Some(2.0), Some(999.0), None],
            cloud_cover: vec![None, Some(70.0), None, None],
            is_day: vec![None, Some(0.0), Some(1.0), None],
            ..Hourly::default()
        };
        let hours = hourly.hours();
        assert_eq!(hours.len(), 2);
        assert_eq!(hours[0].time, 3600);
        assert_eq!(
            hours[0].condition,
            Some(cosmic_weather_core::Condition::MostlyCloudy)
        );
        assert!(hours[0].night && !hours[1].night);
        assert_eq!(hours[1].condition, None);
        assert_eq!(hours[1].precipitation, 0.0);
    }

    #[test]
    fn answers_that_are_not_forecasts_are_refused() {
        for (json, reason) in [
            (r#"{"error":true,"reason":"nope"}"#, "no hourly"),
            (
                r#"{"hourly":{"time":[0],"temperature_2m":[null]}}"#,
                "no hourly",
            ),
            ("<html>", "expected value"),
        ] {
            let error = parse(json.as_bytes(), 0, Source::OpenMeteo).unwrap_err();
            assert!(matches!(error, Error::Parse { .. }), "{error}");
            assert!(error.to_string().contains(reason), "{error}");
        }
    }
}
