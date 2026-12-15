//! Prints `MeteoSwiss`'s local forecast for a postal code or a name:
//!
//! ```sh
//! cargo run -p cosmic-weather-meteoswiss --example forecast -- 8052
//! ```

use cosmic_weather_core::{Clock, Units};
use cosmic_weather_meteoswiss::MeteoSwiss;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let query = if query.is_empty() { "8052" } else { &query };
    let meteoswiss = MeteoSwiss::new("cosmic-weather-applet/example");
    let points = meteoswiss.points(&std::env::temp_dir().join("cosmic-weather-example"))?;
    let found = points.search(query, 5);
    let Some(point) = found.first() else {
        return Err(format!("MeteoSwiss has no point for {query:?}").into());
    };
    for other in &found[1..] {
        println!("also: {} {} ({})", other.postal_code, other.name, other.id);
    }
    let forecast = meteoswiss.forecast_of(point.id)?;
    let clock = Clock::new(&forecast.timezone);
    let units = Units::default();
    println!("{} {} ({})", point.postal_code, point.name, point.id);
    if let Some(now) = forecast.moment(forecast.fetched_at) {
        println!(
            "now: {} {}",
            units.temperature(now.temperature),
            now.condition
                .map_or("?", |condition| condition.label(now.night))
        );
    }
    for warning in forecast.warnings_at(forecast.fetched_at) {
        println!("warning: {}", warning.title());
    }
    for day in &forecast.days {
        println!(
            "{} {}: {} to {}, {}, {}% rain, sun {} to {}, {}",
            clock.weekday(day.start),
            clock.date(day.start),
            units.temperature(day.low),
            units.temperature(day.high),
            units.precipitation(day.precipitation),
            day.precipitation_probability.unwrap_or(0),
            day.sunrise
                .map_or_else(String::new, |at| clock.time(at, true)),
            day.sunset
                .map_or_else(String::new, |at| clock.time(at, true)),
            day.condition
                .map_or("?", |condition| condition.label(false)),
        );
    }
    println!(
        "{} hours, fresh until {}",
        forecast.hours.len(),
        forecast
            .valid_until
            .map_or_else(|| "?".to_owned(), |at| clock.time(at, true))
    );
    Ok(())
}
