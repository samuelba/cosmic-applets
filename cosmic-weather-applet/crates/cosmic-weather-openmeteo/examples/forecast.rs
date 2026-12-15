//! Prints Open-Meteo's forecast for the first place a name finds:
//!
//! ```sh
//! cargo run -p cosmic-weather-openmeteo --example forecast -- New York
//! ```

use cosmic_weather_core::{Clock, Provider, Units};
use cosmic_weather_openmeteo::OpenMeteo;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let query = if query.is_empty() { "New York" } else { &query };
    let open_meteo = OpenMeteo::new("cosmic-weather-applet/example");
    let places = open_meteo.search(query, 5)?;
    let Some(place) = places.first() else {
        return Err(format!("Open-Meteo finds no place named {query:?}").into());
    };
    for other in &places[1..] {
        println!("also: {}, {}", other.name, other.whereabouts());
    }
    let forecast = open_meteo.forecast(place)?;
    let clock = Clock::new(&forecast.timezone);
    let units = Units::of_country(&place.country_code);
    println!("{}, {}", place.name, place.whereabouts());
    if let Some(now) = forecast.moment(forecast.fetched_at) {
        println!(
            "now: {} {}, wind {}",
            units.temperature(now.temperature),
            now.condition
                .map_or("?", |condition| condition.label(now.night)),
            now.wind_speed
                .map_or_else(String::new, |speed| units.speed(speed)),
        );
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
    println!("{} hours", forecast.hours.len());
    Ok(())
}
