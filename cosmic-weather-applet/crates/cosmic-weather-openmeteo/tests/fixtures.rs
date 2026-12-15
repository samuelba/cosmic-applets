//! The provider against answers recorded from Open-Meteo on 2026-12-15, and a fake service.

use cosmic_weather_core::http::fake::{Answer, Server};
use cosmic_weather_core::{
    Clock, Condition, Error, HOUR, Location, Provider, Source, SunEventKind, UnixTime,
};
use cosmic_weather_openmeteo::{OpenMeteo, parse};

const NEW_YORK: &[u8] = include_bytes!("fixtures/new_york.json");
const ZURICH_ICON_CH: &[u8] = include_bytes!("fixtures/zurich_icon_ch.json");
const SEARCH_ZURICH: &[u8] = include_bytes!("fixtures/search_zurich.json");
const SEARCH_NOTHING: &[u8] = include_bytes!("fixtures/search_nothing.json");

/// When the answers were recorded: 2026-12-15 10:15 in New York, 16:15 in Zürich.
const NOW: UnixTime = 1_797_347_700;

#[test]
fn new_yorks_forecast_reads_in_its_own_time() {
    let forecast = parse(NEW_YORK, NOW, Source::OpenMeteo).unwrap();
    assert_eq!(forecast.source, Source::OpenMeteo);
    assert_eq!(forecast.timezone, "America/New_York");
    assert_eq!(forecast.valid_until, None);

    let current = forecast.current.unwrap();
    assert_eq!(current.temperature, 16.6);
    assert_eq!(current.apparent, Some(17.6));
    assert_eq!(current.humidity, Some(98.0));
    assert_eq!(current.condition, Some(Condition::Overcast));
    assert_eq!(current.cloud_cover, Some(1.0));
    assert_eq!(current.wind_direction, Some(179.0));
    assert!(!current.night);

    let clock = Clock::new(&forecast.timezone);
    assert_eq!(forecast.hours.len(), 168);
    assert_eq!(clock.hour(forecast.hours[0].time), 0);
    assert!(forecast.hours[0].night);
    assert!(
        forecast
            .hours
            .windows(2)
            .all(|pair| pair[1].time == pair[0].time + HOUR)
    );
    assert_eq!(forecast.hours[0].precipitation_probability, Some(19));
    assert_eq!(forecast.hours[0].gusts, Some(44.6));
    assert_eq!(forecast.hours[0].uv, Some(0.0));

    assert_eq!(forecast.days.len(), 7);
    let today = &forecast.days[0];
    assert_eq!(today.start, clock.midnight(NOW));
    assert_eq!((today.low, today.high), (11.8, 17.9));
    assert_eq!(today.condition, Some(Condition::Rain));
    assert_eq!(today.precipitation, 26.3);
    assert_eq!(today.precipitation_probability, Some(85));
    assert_eq!(clock.time(today.sunrise.unwrap(), false), "7:12 AM");
    assert_eq!(clock.time(today.sunset.unwrap(), false), "4:29 PM");
    assert_eq!(today.sunshine_hours, Some(0.0));
    assert_eq!(today.uv_max, Some(0.8));
    assert_eq!(today.wind_direction, Some(207.0));
    assert!((forecast.days[2].sunshine_hours.unwrap() - 8.86).abs() < 0.01);

    let now = forecast.moment(NOW).unwrap();
    assert_eq!(now.temperature, 16.6);
    assert_eq!(now.uv, forecast.hour_at(NOW).unwrap().uv);
    let next = forecast.next_sun_event(NOW).unwrap();
    assert_eq!(
        (next.kind, next.time),
        (SunEventKind::Sunset, today.sunset.unwrap())
    );
    assert_eq!(forecast.temperature_span(), Some((0.1, 17.9)));
    for index in 0..7 {
        assert_eq!(forecast.day_hours(index).len(), 24, "{index}");
    }
}

#[test]
fn meteoswisss_model_ends_after_five_days() {
    let forecast = parse(ZURICH_ICON_CH, NOW, Source::MeteoSwissModel).unwrap();
    assert_eq!(forecast.source, Source::MeteoSwissModel);
    assert_eq!(forecast.timezone, "Europe/Zurich");
    assert_eq!(forecast.hours.len(), 134);
    assert_eq!(forecast.days.len(), 5);
    assert!(forecast.hours.iter().all(|hour| hour.uv.is_none()));
    assert_eq!(forecast.days[0].uv_max, None);
    assert_eq!((forecast.days[0].low, forecast.days[0].high), (3.3, 10.1));
    assert_eq!(
        forecast.current.unwrap().condition,
        Some(Condition::MostlyClear)
    );
    // The model has no chance of rain for its last hours.
    assert_eq!(forecast.hours[133].precipitation_probability, None);
    assert!(forecast.hours[100].precipitation_probability.is_some());
    assert!(forecast.days[4].sunrise.is_some());
}

fn place(latitude: f64, longitude: f64) -> Location {
    Location {
        latitude,
        longitude,
        ..Location::default()
    }
}

#[test]
fn the_forecast_is_asked_for_by_coordinates_and_model() {
    let server = Server::start(vec![
        Answer::ok(NEW_YORK),
        Answer::ok(ZURICH_ICON_CH),
        Answer::status(
            400,
            r#"{"error":true,"reason":"Latitude must be in range of -90 to 90°. Given: 999.0."}"#,
        ),
    ]);
    let url = format!("{}/v1/forecast", server.url);
    let open_meteo = OpenMeteo::with_urls("test", &url, "");
    let forecast = open_meteo.forecast(&place(40.7143, -74.006)).unwrap();
    assert_eq!(forecast.source, Source::OpenMeteo);
    assert!(forecast.fetched_at > NOW - 365 * 24 * HOUR);

    let model = OpenMeteo::with_urls("test", &url, "").meteoswiss_model();
    let forecast = model.forecast(&place(47.424_25, 8.547_253)).unwrap();
    assert_eq!(forecast.source, Source::MeteoSwissModel);

    let error = open_meteo.forecast(&place(999.0, 8.0)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Open-Meteo answered 400: Latitude must be in range of -90 to 90°. Given: 999.0."
    );

    let paths: Vec<_> = server.requests().into_iter().map(|r| r.path).collect();
    assert!(paths[0].starts_with("/v1/forecast?latitude=40.7143&longitude=-74.0060&current="));
    assert!(paths[0].ends_with("&timezone=auto&timeformat=unixtime&forecast_days=16"));
    assert!(!paths[0].contains(' '));
    assert!(paths[1].starts_with("/v1/forecast?latitude=47.4243&longitude=8.5473&"));
    assert!(paths[1].ends_with("&models=meteoswiss_icon_seamless"));
}

#[test]
fn places_are_found_by_name() {
    let server = Server::start(vec![
        Answer::ok(SEARCH_ZURICH),
        Answer::ok(SEARCH_NOTHING),
        Answer::status(500, ""),
    ]);
    let open_meteo = OpenMeteo::with_urls("test", "", &format!("{}/v1/search", server.url));
    let places = open_meteo.search(" Zürich ", 5).unwrap();
    assert_eq!(places.len(), 5);
    let zurich = &places[0];
    assert_eq!(zurich.name, "Zurich");
    assert_eq!(zurich.whereabouts(), "Canton of Zurich, Switzerland");
    assert_eq!(zurich.country_code, "CH");
    assert_eq!(zurich.timezone, "Europe/Zurich");
    assert_eq!((zurich.latitude, zurich.longitude), (47.366_67, 8.55));
    assert_eq!(zurich.meteoswiss_point, None);
    assert_eq!(places[1].country_code, "NL");

    assert!(open_meteo.search("qqqqzzzzxx", 5).unwrap().is_empty());
    assert!(matches!(
        open_meteo.search("Bern", 5),
        Err(Error::Status { status: 500, .. })
    ));
    assert!(
        open_meteo.search("Z", 5).unwrap().is_empty(),
        "too short to ask"
    );
    assert!(open_meteo.search("  ", 5).unwrap().is_empty());

    let paths: Vec<_> = server.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(
        paths[0],
        "/v1/search?name=Z%C3%BCrich&count=5&language=en&format=json"
    );
    assert_eq!(paths.len(), 3);
}
