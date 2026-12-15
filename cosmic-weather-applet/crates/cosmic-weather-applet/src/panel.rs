//! What the panel shows of the weather: an icon and a few short texts, in the user's order.

use std::fmt::Write as _;

use cosmic_weather_core::{Condition, SunEventKind};

use crate::config::PanelItem;
use crate::icons::Glyph;
use crate::model::Model;

/// The picture in front of a piece of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Condition(Option<Condition>, bool),
    Glyph(Glyph),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Which of the panel's items this is.
    pub item: PanelItem,
    pub mark: Option<Mark>,
    pub text: String,
}

impl Piece {
    fn text(item: PanelItem, text: impl Into<String>) -> Self {
        Self {
            item,
            mark: None,
            text: text.into(),
        }
    }

    fn marked(item: PanelItem, glyph: Glyph, text: impl Into<String>) -> Self {
        Self {
            item,
            mark: Some(Mark::Glyph(glyph)),
            text: text.into(),
        }
    }

    fn icon(condition: Option<Condition>, night: bool) -> Self {
        Self {
            item: PanelItem::Icon,
            mark: Some(Mark::Condition(condition, night)),
            text: String::new(),
        }
    }
}

/// How many hours ahead the chance of rain looks.
const RAIN_AHEAD_HOURS: u32 = 3;

/// The arrow for where the wind comes from, or the plain wind when nobody knows.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn wind_glyph(direction: Option<f32>) -> Glyph {
    direction.map_or(Glyph::Wind, |degrees| {
        Glyph::WindFrom(degrees.rem_euclid(360.0).round() as u16)
    })
}

/// The panel's pieces. Without a forecast it is the applet's icon and, while one is on its
/// way, an ellipsis.
pub fn pieces(model: &Model) -> Vec<Piece> {
    let Some(moment) = model.moment() else {
        let icon = Piece::icon(None, false);
        return if model.location().is_some() {
            let waiting = if model.loading { "…" } else { "–" };
            vec![icon, Piece::text(PanelItem::Temperature, waiting)]
        } else {
            vec![icon]
        };
    };
    let units = model.config.units;
    let forecast = model.weather.as_ref();
    let piece = |item: PanelItem| -> Option<Piece> {
        match item {
            PanelItem::Icon => Some(Piece::icon(moment.condition, moment.night)),
            PanelItem::Temperature => {
                Some(Piece::text(item, units.temperature(moment.temperature)))
            }
            PanelItem::FeelsLike => moment.apparent.map(|apparent| {
                Piece::marked(item, Glyph::Thermometer, units.temperature(apparent))
            }),
            PanelItem::Condition => moment
                .condition
                .map(|condition| Piece::text(item, condition.label(moment.night))),
            PanelItem::HighLow => forecast?.day_at(model.now).map(|day| {
                let (high, low) = (units.temperature(day.high), units.temperature(day.low));
                Piece::text(item, format!("{high} / {low}"))
            }),
            PanelItem::RainProbability => forecast?
                .precipitation_probability(model.now, RAIN_AHEAD_HOURS)
                .map(|chance| Piece::marked(item, Glyph::Umbrella, format!("{chance}%"))),
            PanelItem::Precipitation => moment
                .precipitation
                .map(|amount| Piece::marked(item, Glyph::Drop, units.precipitation(amount))),
            PanelItem::Wind => moment.wind_speed.map(|speed| {
                Piece::marked(item, wind_glyph(moment.wind_direction), units.speed(speed))
            }),
            PanelItem::Gusts => moment
                .gusts
                .map(|speed| Piece::marked(item, Glyph::Gust, units.speed(speed))),
            PanelItem::NextSunEvent => forecast?.next_sun_event(model.now).map(|event| {
                let glyph = match event.kind {
                    SunEventKind::Sunrise => Glyph::Sunrise,
                    SunEventKind::Sunset => Glyph::Sunset,
                };
                let time = model.clock.time(event.time, model.config.time_24h);
                Piece::marked(item, glyph, time)
            }),
        }
    };
    model
        .config
        .panel_items
        .iter()
        .copied()
        .filter_map(piece)
        .collect()
}

/// What hovering over the panel button says.
pub fn tooltip(model: &Model) -> String {
    let Some(location) = model.location() else {
        return "Weather: add a place".to_owned();
    };
    let Some(moment) = model.moment() else {
        return match &model.error {
            Some(error) => format!("{}: {error}", location.name),
            None => format!("{}: …", location.name),
        };
    };
    let mut line = format!(
        "{}: {}",
        location.name,
        model.config.units.temperature(moment.temperature)
    );
    if let Some(condition) = moment.condition {
        line.push_str(", ");
        line.push_str(&condition.label(moment.night).to_lowercase());
    }
    if let Some(forecast) = &model.weather {
        let updated = model.clock.time(forecast.fetched_at, model.config.time_24h);
        let _ = write!(line, "\nUpdated {updated}");
    }
    line
}

#[cfg(test)]
mod tests {
    use cosmic_weather_core::{SpeedUnit, TemperatureUnit};

    use super::*;
    use crate::config::Config;
    use crate::model::tests::{NOON, model};

    fn texts(model: &Model) -> Vec<String> {
        pieces(model).into_iter().map(|piece| piece.text).collect()
    }

    #[test]
    fn the_default_panel_is_the_icon_and_the_temperature() {
        let model = model();
        assert_eq!(
            pieces(&model),
            [
                Piece::icon(Some(Condition::MostlyClear), false),
                Piece::text(PanelItem::Temperature, "11°"),
            ]
        );
    }

    #[test]
    fn every_item_shows_in_the_chosen_order_and_units() {
        let mut model = model();
        model.config.panel_items = vec![
            PanelItem::NextSunEvent,
            PanelItem::Gusts,
            PanelItem::Wind,
            PanelItem::Precipitation,
            PanelItem::RainProbability,
            PanelItem::HighLow,
            PanelItem::Condition,
            PanelItem::FeelsLike,
            PanelItem::Temperature,
        ];
        assert_eq!(
            texts(&model),
            [
                "16:35",
                "31 km/h",
                "12 km/h",
                "0.0 mm",
                "60%",
                "11° / 2°",
                "Mostly sunny",
                "3°",
                "11°"
            ]
        );
        let marks: Vec<Option<Mark>> = pieces(&model).into_iter().map(|piece| piece.mark).collect();
        assert_eq!(marks[0], Some(Mark::Glyph(Glyph::Sunset)));
        assert_eq!(marks[2], Some(Mark::Glyph(Glyph::WindFrom(225))));
        assert_eq!(marks[4], Some(Mark::Glyph(Glyph::Umbrella)));
        assert_eq!(marks[6], None);

        model.config.units.temperature = TemperatureUnit::Fahrenheit;
        model.config.units.speed = SpeedUnit::Beaufort;
        model.config.time_24h = false;
        assert_eq!(
            texts(&model),
            [
                "4:35 PM",
                "Bft 5",
                "Bft 3",
                "0.0 mm",
                "60%",
                "52° / 36°",
                "Mostly sunny",
                "37°",
                "51°"
            ]
        );
    }

    #[test]
    fn after_sunset_the_next_sunrise_shows() {
        let mut model = model();
        model.config.panel_items = vec![PanelItem::NextSunEvent];
        model.now = NOON + 8 * 3600;
        let shown = pieces(&model);
        assert_eq!(shown[0].mark, Some(Mark::Glyph(Glyph::Sunrise)));
        assert_eq!(shown[0].text, "08:00");
    }

    #[test]
    fn what_is_not_known_is_left_out() {
        let mut model = model();
        model.config.panel_items = vec![PanelItem::Temperature, PanelItem::Wind, PanelItem::Gusts];
        let weather = model.weather.as_mut().unwrap();
        for hour in &mut weather.hours {
            hour.wind_speed = None;
            hour.wind_direction = None;
        }
        assert_eq!(texts(&model), ["11°", "31 km/h"]);
        assert_eq!(wind_glyph(None), Glyph::Wind);
        assert_eq!(wind_glyph(Some(-45.0)), Glyph::WindFrom(315));
    }

    #[test]
    fn without_a_forecast_the_panel_says_so() {
        let mut model = model();
        model.set_weather(None);
        assert_eq!(texts(&model), ["", "–"]);
        model.loading = true;
        assert_eq!(texts(&model), ["", "…"]);
        let empty = Model::new(Config::default(), NOON);
        assert_eq!(texts(&empty), [""]);
    }

    #[test]
    fn the_tooltip_names_the_place_and_the_weather() {
        let mut model = model();
        assert_eq!(tooltip(&model), "Zürich: 11°, mostly sunny\nUpdated 10:50");
        model.set_weather(None);
        assert_eq!(tooltip(&model), "Zürich: …");
        model.error = Some(cosmic_weather_core::Error::NoData("nothing".into()));
        assert_eq!(tooltip(&model), "Zürich: nothing");
        assert_eq!(
            tooltip(&Model::new(Config::default(), NOON)),
            "Weather: add a place"
        );
    }
}
