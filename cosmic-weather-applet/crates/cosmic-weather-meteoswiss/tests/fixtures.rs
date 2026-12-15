//! The provider against answers recorded from `MeteoSwiss` on 2026-12-15, and a fake service.

use std::time::{Duration, SystemTime};

use cosmic_weather_core::http::fake::{Answer, Server};
use cosmic_weather_core::{
    Clock, Condition, Error, HOUR, Location, Provider, Source, UnixTime, WarningKind,
};
use cosmic_weather_meteoswiss::{MeteoSwiss, Points, parse};

const ZURICH: &[u8] = include_bytes!("fixtures/zurich.json");
const DAVOS: &[u8] = include_bytes!("fixtures/davos.json");
const BELLINZONA: &[u8] = include_bytes!("fixtures/bellinzona.json");
const POINTS: &[u8] = include_bytes!("fixtures/points.csv");

/// 2026-12-15 00:00 in Zürich, where the recorded forecasts begin.
const MIDNIGHT: UnixTime = 1_797_289_200;
/// 16:15 that day, about when they were recorded.
const NOW: UnixTime = MIDNIGHT + 16 * HOUR + 900;

#[test]
fn the_local_forecast_of_zurich_reads_as_the_website_shows_it() {
    let forecast = parse(ZURICH, NOW, Some(NOW + 420)).unwrap();
    assert_eq!(forecast.source, Source::MeteoSwiss);
    assert_eq!(forecast.timezone, "Europe/Zurich");
    assert_eq!(forecast.valid_until, Some(NOW + 420));
    assert!(forecast.warnings.is_empty());

    let current = forecast.current.unwrap();
    assert_eq!(current.temperature, 10.7);
    assert_eq!(current.condition, Some(Condition::Clear));
    assert!(!current.night);

    assert_eq!(forecast.hours.len(), 144);
    assert_eq!(forecast.hours[0].time, MIDNIGHT);
    assert_eq!(forecast.hours[0].temperature, 7.1);
    assert!(forecast.hours[0].night && !forecast.hours[12].night);
    assert!(
        forecast
            .hours
            .windows(2)
            .all(|pair| pair[1].time == pair[0].time + HOUR)
    );
    assert_eq!(forecast.hours[0].condition, Some(Condition::MostlyClear));
    assert_eq!(forecast.hours[0].wind_speed, Some(6.5));
    assert_eq!(forecast.hours[2].wind_direction, Some(205.0));
    assert_eq!(forecast.hours[3].wind_direction, Some(197.0));
    assert!(forecast.hours[100].temperature_range.is_some());

    assert_eq!(forecast.days.len(), 6);
    let today = &forecast.days[0];
    assert_eq!(today.start, MIDNIGHT);
    assert_eq!((today.low, today.high), (3.0, 11.0));
    assert_eq!(today.condition, Some(Condition::Clear));
    assert_eq!(today.precipitation, 0.0);
    let clock = Clock::new(&forecast.timezone);
    assert_eq!(clock.time(today.sunrise.unwrap(), true), "08:06");
    assert_eq!(clock.time(today.sunset.unwrap(), true), "16:35");
    assert!(today.sunshine_hours.unwrap() > 1.0);
    assert!(today.wind_max.unwrap() <= today.gust_max.unwrap());
    assert_eq!(forecast.days[5].condition, Some(Condition::LightRain));
    assert_eq!(forecast.days[5].precipitation_range, Some((0.0, 6.9)));
    assert_eq!(forecast.temperature_span(), Some((1.0, 11.0)));

    let now = forecast.moment(NOW).unwrap();
    assert_eq!(now.temperature, 10.7);
    assert!(!now.night);
    assert_eq!(
        forecast.next_sun_event(NOW).map(|event| event.time),
        today.sunset
    );
    for (index, day) in forecast.days.iter().enumerate() {
        assert_eq!(forecast.day_hours(index).len(), 24, "{index}");
        assert_eq!(clock.hour(day.start), 0);
    }
}

#[test]
fn rain_adds_up_to_the_days_amount() {
    let forecast = parse(DAVOS, NOW, None).unwrap();
    let fallen: f32 = forecast
        .day_hours(0)
        .iter()
        .map(|hour| hour.precipitation)
        .sum();
    assert_eq!(forecast.days[0].precipitation, 0.1);
    assert!((fallen - 0.1).abs() < 0.05, "{fallen}");
    let chances: Vec<_> = forecast
        .days
        .iter()
        .filter_map(|day| day.precipitation_probability)
        .collect();
    assert_eq!(chances.len(), 6);
    assert_eq!(chances.iter().max(), Some(&80));
    assert_eq!(
        chances[0], 0,
        "a dry day's rain came before the forecast began"
    );
}

#[test]
fn warnings_come_with_their_kind_level_and_link() {
    let davos = parse(DAVOS, NOW, None).unwrap();
    let avalanches = &davos.warnings[0];
    assert_eq!(avalanches.kind, WarningKind::Avalanches);
    assert_eq!(avalanches.level, 3);
    assert_eq!(avalanches.title(), "Avalanches: significant danger");
    assert_eq!(avalanches.text, "");
    assert_eq!(avalanches.url.as_deref(), Some("https://www.slf.ch/qr/wr"));
    assert!(!avalanches.outlook);
    assert_eq!(davos.warnings_at(NOW).len(), 1);
    assert!(davos.warnings_at(avalanches.valid_to.unwrap()).is_empty());

    let bellinzona = parse(BELLINZONA, NOW, None).unwrap();
    let fire = &bellinzona.warnings[0];
    assert_eq!(fire.kind, WarningKind::ForestFire);
    assert!(fire.text.starts_with("More information on measures"));
    assert_eq!(fire.valid_to, None);
    assert!(fire.url.as_deref().unwrap().contains("natural-hazards.ch"));
}

#[test]
fn points_are_found_by_postal_code_and_by_name() {
    let points = Points::parse(POINTS).unwrap();
    assert_eq!(points.len(), 15, "only the postal codes");
    assert_eq!(points.get(805_200).unwrap().name, "Zürich");
    assert_eq!(points.get(1), None, "stations have no local forecast");

    let ids = |query: &str| -> Vec<u32> {
        points
            .search(query, 10)
            .iter()
            .map(|point| point.id)
            .collect()
    };
    assert_eq!(ids("8052"), [805_200]);
    assert_eq!(ids("805"), [805_000, 805_100, 805_200]);
    assert_eq!(ids("zurich").len(), 5);
    assert_eq!(ids("ZÜRICH 8046"), [804_600]);
    assert_eq!(ids("geneve"), [120_100]);
    assert_eq!(ids("1000"), [100_025, 100_026]);
    assert_eq!(ids("gallen"), [900_000]);
    assert_eq!(ids("b"), [301_100, 400_100, 650_000], "by postal code");
    assert_eq!(ids("an"), [100_025, 100_026]);
    assert_eq!(points.search("zurich", 2).len(), 2);
    assert!(ids("").is_empty() && ids("  ").is_empty() && ids("Paris").is_empty());
    assert!(ids("9999").is_empty());

    let location = points.get(805_200).unwrap().location();
    assert_eq!(location.meteoswiss_point, Some(805_200));
    assert_eq!(location.whereabouts(), "8052, Switzerland");
    assert_eq!(location.timezone, "Europe/Zurich");
}

#[test]
fn a_place_gets_its_nearest_point() {
    let points = Points::parse(POINTS).unwrap();
    // The centre of Zürich, as a geocoder has it.
    let (point, distance) = points.nearest(47.366_67, 8.55).unwrap();
    assert_eq!(point.id, 800_100);
    assert!(distance < 2.0, "{distance}");
    let (point, _) = points.nearest(46.8, 9.83).unwrap();
    assert_eq!(point.name, "Davos Platz");
}

fn swiss(point: u32) -> Location {
    Location {
        name: "Zürich".into(),
        meteoswiss_point: Some(point),
        ..Location::default()
    }
}

#[test]
fn the_forecast_is_asked_for_by_point_and_kept_as_long_as_the_service_says() {
    let server = Server::start(vec![
        Answer::ok(ZURICH).header("Expires", "Tue, 15 Dec 2026 14:52:48 GMT"),
        Answer::status(404, r#"{"msg":"PLZ not found","statusCode":null}"#),
        Answer::ok("{}"),
    ]);
    let meteoswiss = MeteoSwiss::with_urls("test", &format!("{}/v1/plzDetail", server.url), "");
    let forecast = meteoswiss.forecast(&swiss(805_200)).unwrap();
    assert_eq!(forecast.valid_until, Some(1_797_346_368));
    assert_eq!(forecast.days.len(), 6);
    assert!(forecast.fetched_at > NOW - 365 * 24 * HOUR);

    let unknown = meteoswiss.forecast(&swiss(999_999)).unwrap_err();
    assert_eq!(
        unknown.to_string(),
        "MeteoSwiss answered 404: PLZ not found"
    );
    assert!(matches!(
        meteoswiss.forecast(&swiss(1)),
        Err(Error::Parse { .. })
    ));
    let paths: Vec<_> = server.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths[0], "/v1/plzDetail?plz=805200");

    let abroad = meteoswiss.forecast(&Location {
        name: "Paris".into(),
        ..Location::default()
    });
    assert_eq!(
        abroad.unwrap_err().to_string(),
        "MeteoSwiss has no local forecast for Paris"
    );
}

#[test]
fn the_points_are_kept_and_asked_for_again_only_when_old() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(vec![
        Answer::ok(POINTS).header("ETag", "\"v1\""),
        Answer::status(304, ""),
        Answer::status(500, "oops"),
        Answer::ok("not a catalogue"),
    ]);
    let meteoswiss = MeteoSwiss::with_urls("test", "", &format!("{}/points.csv", server.url));
    let file = dir.path().join("meteoswiss-points.csv");
    let age = |days: u64| {
        let then = SystemTime::now() - Duration::from_secs(days * 24 * 3600);
        std::fs::File::open(&file)
            .unwrap()
            .set_modified(then)
            .unwrap();
    };

    assert_eq!(meteoswiss.points(dir.path()).unwrap().len(), 15);
    assert_eq!(meteoswiss.points(dir.path()).unwrap().len(), 15);
    assert_eq!(
        server.requests().len(),
        1,
        "the young list is not asked for"
    );

    age(31);
    assert_eq!(meteoswiss.points(dir.path()).unwrap().len(), 15);
    let asked = server.requests();
    assert!(
        asked[0]
            .headers
            .contains(&"if-none-match: \"v1\"".to_owned())
    );
    assert_eq!(meteoswiss.points(dir.path()).unwrap().len(), 15);
    assert!(server.requests().is_empty(), "unchanged, so young again");

    age(31);
    assert_eq!(
        meteoswiss.points(dir.path()).unwrap().len(),
        15,
        "a broken service"
    );
    assert_eq!(
        meteoswiss.points(dir.path()).unwrap().len(),
        15,
        "a broken list"
    );
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn without_a_kept_list_a_broken_service_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(vec![
        Answer::status(503, "down"),
        Answer::ok("not a catalogue"),
    ]);
    let meteoswiss = MeteoSwiss::with_urls("test", "", &server.url);
    let cache = dir.path().join("not/there/yet");
    assert!(matches!(
        meteoswiss.points(&cache),
        Err(Error::Status { status: 503, .. })
    ));
    assert!(matches!(
        meteoswiss.points(&cache),
        Err(Error::Parse { .. })
    ));
}
