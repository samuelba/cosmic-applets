//! Reading the answer of the app's `plzDetail` into a forecast.

use cosmic_weather_core::{
    Clock, Current, Day, Error, Forecast, HOUR, Hour, Source, UnixTime, Warning, WarningKind,
};
use serde::Deserialize;

use crate::{SERVICE, TIMEZONE, icons};

/// The number the service puts where it has no value.
const NO_DATA: f32 = 32767.0;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlzDetail {
    current_weather: Option<CurrentWeather>,
    #[serde(default)]
    forecast: Vec<DayForecast>,
    graph: Option<Graph>,
    #[serde(default)]
    warnings: Vec<RawWarning>,
}

#[derive(Debug, Deserialize)]
struct CurrentWeather {
    icon: Option<u16>,
    temperature: Option<f32>,
    /// In milliseconds, like every time of the service.
    time: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DayForecast {
    day_date: String,
    icon_day: Option<u16>,
    temperature_max: Option<f32>,
    temperature_min: Option<f32>,
    precipitation: Option<f32>,
    precipitation_min: Option<f32>,
    precipitation_max: Option<f32>,
}

/// Series that begin at `start`: one value an hour, or one every three hours. Rain comes every
/// ten minutes, as a rate in mm/h, until `start_low_resolution`, and as an hour's amount after.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Graph {
    start: i64,
    start_low_resolution: Option<i64>,
    #[serde(rename = "temperatureMean1h")]
    temperature: Vec<Option<f32>>,
    #[serde(rename = "temperatureMin1h")]
    temperature_min: Vec<Option<f32>>,
    #[serde(rename = "temperatureMax1h")]
    temperature_max: Vec<Option<f32>>,
    #[serde(rename = "precipitation10m")]
    rain_10m: Vec<Option<f32>>,
    #[serde(rename = "precipitationMin10m")]
    rain_min_10m: Vec<Option<f32>>,
    #[serde(rename = "precipitationMax10m")]
    rain_max_10m: Vec<Option<f32>>,
    #[serde(rename = "precipitation1h")]
    rain_1h: Vec<Option<f32>>,
    #[serde(rename = "precipitationMin1h")]
    rain_min_1h: Vec<Option<f32>>,
    #[serde(rename = "precipitationMax1h")]
    rain_max_1h: Vec<Option<f32>>,
    #[serde(rename = "precipitationProbability3h")]
    rain_probability: Vec<Option<f32>>,
    #[serde(rename = "weatherIcon3h")]
    icon: Vec<Option<u16>>,
    #[serde(rename = "windSpeed1h")]
    wind_speed: Vec<Option<f32>>,
    #[serde(rename = "windDirection3h")]
    wind_direction: Vec<Option<f32>>,
    #[serde(rename = "gustSpeed1h")]
    gusts: Vec<Option<f32>>,
    #[serde(rename = "sunshine1h")]
    sunshine: Vec<Option<f32>>,
    sunrise: Vec<i64>,
    sunset: Vec<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawWarning {
    warn_type: Option<u8>,
    warn_level: Option<u8>,
    text: Option<String>,
    valid_from: Option<i64>,
    valid_to: Option<i64>,
    #[serde(default)]
    outlook: bool,
    #[serde(default)]
    links: Vec<Link>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link {
    url: Option<String>,
    alt_url: Option<String>,
}

/// The value of a series at `index`, when the service has one.
fn value(series: &[Option<f32>], index: usize) -> Option<f32> {
    series
        .get(index)
        .copied()
        .flatten()
        .filter(|value| value.is_finite() && *value < NO_DATA)
}

/// The mean of the values of a series from `from` on, `count` of them, when none is missing.
fn mean(series: &[Option<f32>], from: usize, count: u8) -> Option<f32> {
    let sum = (from..from + usize::from(count))
        .map(|index| value(series, index))
        .sum::<Option<f32>>()?;
    Some(sum / f32::from(count))
}

fn seconds(milliseconds: i64) -> UnixTime {
    milliseconds.div_euclid(1000)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn percent(value: f32) -> u8 {
    value.round().clamp(0.0, 100.0) as u8
}

impl Graph {
    /// How many hours the ten-minute rain covers.
    fn fine_hours(&self) -> usize {
        let Some(low) = self.start_low_resolution else {
            return 0;
        };
        usize::try_from((low - self.start).div_euclid(3_600_000)).unwrap_or(0)
    }

    /// An hour's rain from one of the three pairs of series: the amount, its low or its high.
    fn rain(&self, fine: &[Option<f32>], coarse: &[Option<f32>], index: usize) -> Option<f32> {
        let fine_hours = self.fine_hours();
        if index < fine_hours {
            mean(fine, index * 6, 6)
        } else {
            value(coarse, index - fine_hours)
        }
    }

    /// The hours from `start` on, until the first without a temperature.
    fn hours(&self, night: impl Fn(UnixTime) -> Option<bool>) -> Vec<Hour> {
        let start = seconds(self.start);
        (0..self.temperature.len())
            .map_while(|index| {
                let temperature = value(&self.temperature, index)?;
                let time = start + HOUR * UnixTime::try_from(index).ok()?;
                let symbol = self
                    .icon
                    .get(index / 3)
                    .copied()
                    .flatten()
                    .and_then(icons::condition);
                let range = |low: Option<f32>, high: Option<f32>| {
                    low.zip(high).filter(|(low, high)| low < high)
                };
                Some(Hour {
                    time,
                    temperature,
                    temperature_range: range(
                        value(&self.temperature_min, index),
                        value(&self.temperature_max, index),
                    ),
                    apparent: None,
                    precipitation: self
                        .rain(&self.rain_10m, &self.rain_1h, index)
                        .unwrap_or(0.0),
                    precipitation_range: range(
                        self.rain(&self.rain_min_10m, &self.rain_min_1h, index),
                        self.rain(&self.rain_max_10m, &self.rain_max_1h, index),
                    ),
                    precipitation_probability: value(&self.rain_probability, index / 3)
                        .map(percent),
                    condition: symbol.map(|(condition, _)| condition),
                    night: night(time + HOUR / 2)
                        .or(symbol.map(|(_, night)| night))
                        .unwrap_or(false),
                    wind_speed: value(&self.wind_speed, index),
                    wind_direction: value(&self.wind_direction, index / 3),
                    gusts: value(&self.gusts, index),
                    sunshine_minutes: value(&self.sunshine, index),
                    humidity: None,
                    uv: None,
                    cloud_cover: None,
                })
            })
            .collect()
    }
}

/// Reads the service's answer. `fetched_at` is now, and `valid_until` what its `Expires` header
/// said.
pub fn parse(
    json: &[u8],
    fetched_at: UnixTime,
    valid_until: Option<UnixTime>,
) -> Result<Forecast, Error> {
    let detail: PlzDetail =
        serde_json::from_slice(json).map_err(|error| Error::parse(SERVICE, error))?;
    let graph = detail
        .graph
        .ok_or_else(|| Error::parse(SERVICE, "it has no hourly forecast"))?;
    let clock = Clock::new(TIMEZONE);

    let suns: Vec<(UnixTime, UnixTime)> = graph
        .sunrise
        .iter()
        .zip(&graph.sunset)
        .map(|(rise, set)| (seconds(*rise), seconds(*set)))
        .collect();
    let night = |time: UnixTime| {
        let midnight = clock.midnight(time);
        let next = clock.next_midnight(time);
        suns.iter()
            .find(|(rise, _)| (midnight..next).contains(rise))
            .map(|(rise, set)| time < *rise || time >= *set)
    };
    let hours = graph.hours(night);
    if hours.is_empty() {
        return Err(Error::parse(SERVICE, "its hourly forecast is empty"));
    }

    let days = detail
        .forecast
        .iter()
        .filter_map(|day| {
            let start = clock.midnight_of(&day.day_date)?;
            let end = clock.next_midnight(start);
            let of_day: Vec<&Hour> = hours
                .iter()
                .filter(|hour| (start..end).contains(&hour.time))
                .collect();
            let highest = |pick: fn(&Hour) -> Option<f32>| {
                of_day.iter().filter_map(|hour| pick(hour)).reduce(f32::max)
            };
            let sun = suns.iter().find(|(rise, _)| (start..end).contains(rise));
            let sunshine: Vec<f32> = of_day
                .iter()
                .filter_map(|hour| hour.sunshine_minutes)
                .collect();
            Some(Day {
                start,
                condition: day
                    .icon_day
                    .and_then(icons::condition)
                    .map(|(condition, _)| condition),
                low: day.temperature_min?,
                high: day.temperature_max?,
                precipitation: day.precipitation.unwrap_or(0.0),
                precipitation_range: day
                    .precipitation_min
                    .zip(day.precipitation_max)
                    .filter(|(low, high)| low < high),
                precipitation_probability: of_day
                    .iter()
                    .filter_map(|hour| hour.precipitation_probability)
                    .max(),
                sunrise: sun.map(|(rise, _)| *rise),
                sunset: sun.map(|(_, set)| *set),
                sunshine_hours: (!sunshine.is_empty()).then(|| sunshine.iter().sum::<f32>() / 60.0),
                uv_max: None,
                wind_max: highest(|hour| hour.wind_speed),
                gust_max: highest(|hour| hour.gusts),
                wind_direction: None,
            })
        })
        .collect();

    let current = detail.current_weather.and_then(|current| {
        let time = seconds(current.time?);
        let symbol = current.icon.and_then(icons::condition);
        Some(Current {
            time,
            temperature: current.temperature.filter(|value| *value < NO_DATA)?,
            condition: symbol.map(|(condition, _)| condition),
            night: night(time)
                .or(symbol.map(|(_, night)| night))
                .unwrap_or(false),
            apparent: None,
            humidity: None,
            wind_speed: None,
            wind_direction: None,
            gusts: None,
            precipitation: None,
            cloud_cover: None,
        })
    });

    Ok(Forecast {
        valid_until,
        current,
        hours,
        days,
        warnings: detail.warnings.into_iter().map(warning).collect(),
        ..Forecast::empty(Source::MeteoSwiss, fetched_at, TIMEZONE)
    })
}

fn warning(raw: RawWarning) -> Warning {
    let kind = match raw.warn_type {
        Some(0) => WarningKind::Wind,
        Some(1) => WarningKind::Thunderstorm,
        Some(2) => WarningKind::Rain,
        Some(3) => WarningKind::Snow,
        Some(4) => WarningKind::SlipperyRoads,
        Some(5) => WarningKind::Frost,
        Some(6) => WarningKind::Thaw,
        Some(7) => WarningKind::Heat,
        Some(8) => WarningKind::Avalanches,
        Some(9) => WarningKind::Earthquake,
        Some(10) => WarningKind::ForestFire,
        Some(11) => WarningKind::Flood,
        Some(12) => WarningKind::Drought,
        _ => WarningKind::Other,
    };
    // Some links open another app; only those to the web are of use here.
    let url = raw
        .links
        .into_iter()
        .flat_map(|link| [link.url, link.alt_url])
        .flatten()
        .find(|url| url.starts_with("https://"));
    Warning {
        kind,
        level: raw.warn_level.unwrap_or(0),
        text: raw.text.unwrap_or_default().trim().to_owned(),
        valid_from: raw.valid_from.map(seconds),
        valid_to: raw.valid_to.map(seconds),
        outlook: raw.outlook,
        url,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_skip_what_is_missing() {
        let series = [Some(1.0), None, Some(NO_DATA), Some(f32::NAN), Some(3.0)];
        assert_eq!(value(&series, 0), Some(1.0));
        assert_eq!(value(&series, 1), None);
        assert_eq!(value(&series, 2), None);
        assert_eq!(value(&series, 3), None);
        assert_eq!(value(&series, 9), None);
        assert_eq!(mean(&[Some(1.0), Some(2.0), Some(6.0)], 0, 3), Some(3.0));
        assert_eq!(mean(&series, 0, 2), None);
        assert_eq!(mean(&series, 4, 2), None);
        assert_eq!(percent(39.4), 39);
        assert_eq!(percent(250.0), 100);
        assert_eq!(percent(-3.0), 0);
        assert_eq!(seconds(1_797_289_200_999), 1_797_289_200);
    }

    #[test]
    fn rain_is_a_rate_every_ten_minutes_then_an_amount_every_hour() {
        let graph = Graph {
            start: 0,
            start_low_resolution: Some(2 * 3_600_000),
            temperature: vec![Some(1.0); 4],
            rain_10m: [
                [Some(0.6); 6],
                [
                    Some(1.2),
                    Some(0.0),
                    Some(1.2),
                    Some(0.0),
                    Some(1.2),
                    Some(0.0),
                ],
            ]
            .concat(),
            rain_1h: vec![Some(2.5), None],
            ..Graph::default()
        };
        let hours = graph.hours(|_| None);
        let rain: Vec<_> = hours.iter().map(|hour| hour.precipitation).collect();
        assert_eq!(hours.len(), 4);
        assert!((rain[0] - 0.6).abs() < 1e-6 && (rain[1] - 0.6).abs() < 1e-6);
        assert_eq!(rain[2..], [2.5, 0.0]);
        assert_eq!(hours[3].time, 3 * HOUR);
        let hourly_only = Graph {
            temperature: vec![Some(1.0)],
            rain_1h: vec![Some(0.4)],
            ..Graph::default()
        };
        assert_eq!(hourly_only.hours(|_| None)[0].precipitation, 0.4);
    }

    #[test]
    fn the_hours_end_where_the_temperatures_do() {
        let graph = Graph {
            temperature: vec![Some(1.0), Some(2.0), None, Some(4.0)],
            icon: vec![Some(117)],
            ..Graph::default()
        };
        let hours = graph.hours(|_| None);
        assert_eq!(hours.len(), 2);
        assert!(
            hours[0].night,
            "the symbol says so when the sun's times do not"
        );
        assert!(!graph.hours(|_| Some(false))[0].night);
    }

    #[test]
    fn answers_that_are_not_forecasts_are_refused() {
        for (json, reason) in [
            (r#"{"msg":"PLZ not found","statusCode":null}"#, "no hourly"),
            (r#"{"graph":{"start":0}}"#, "is empty"),
            ("<html>", "expected value"),
        ] {
            let error = parse(json.as_bytes(), 0, None).unwrap_err();
            assert!(matches!(error, Error::Parse { .. }), "{error}");
            assert!(error.to_string().contains(reason), "{error}");
        }
    }

    #[test]
    fn warnings_keep_only_links_to_the_web() {
        let raw: RawWarning = serde_json::from_str(
            r#"{"warnType": 42, "links": [{"url": "app://x"}, {"url": "http://plain"},
                {"url": "app://y", "altUrl": "https://example.org/a"}]}"#,
        )
        .unwrap();
        let warning = warning(raw);
        assert_eq!(warning.kind, WarningKind::Other);
        assert_eq!(warning.level, 0);
        assert_eq!(warning.url.as_deref(), Some("https://example.org/a"));
        let kinds: Vec<_> = (0..=12)
            .map(|kind| {
                let raw = serde_json::from_str(&format!(r#"{{"warnType": {kind}}}"#)).unwrap();
                super::warning(raw).kind
            })
            .collect();
        assert_eq!(kinds[0], WarningKind::Wind);
        assert_eq!(kinds[8], WarningKind::Avalanches);
        assert_eq!(kinds[12], WarningKind::Drought);
        let distinct: std::collections::HashSet<_> = kinds.iter().collect();
        assert_eq!(distinct.len(), 13);
    }
}
