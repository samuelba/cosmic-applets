//! The popup's main page: the weather now, the chosen day by the hour, and the days ahead.

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::{Alignment, Background, Border, Color, Length, gradient};
use cosmic::widget::{self, icon, space, text};
use cosmic_applet_update::InstallKind;
use cosmic_weather_core::{Day, Forecast, Hour, Location, Warning};

use super::{El, caption_line, chart, column, glyph, heading_row, row, rule};
use crate::app::Message;
use crate::icons::{self, Glyph, WINDS, compass};
use crate::model::{Model, Page};
use crate::palette;
use crate::panel::wind_glyph;
use crate::scene::Spec;

const HERO_HEIGHT: f32 = 140.0;
const HERO_ICON: u16 = 88;
/// The sky before any weather is known.
const IDLE_SKY: [Color; 2] = [
    Color::from_rgb8(0x3A, 0x4A, 0x66),
    Color::from_rgb8(0x6D, 0x7F, 0x9C),
];
/// How many warnings show before the rest is left to the source's own page.
const WARNINGS_SHOWN: usize = 3;
const WARNING_TEXT_LENGTH: usize = 180;

pub fn page(model: &Model) -> El<'_> {
    let Some(location) = model.location() else {
        return welcome();
    };
    let mut items: Vec<El<'_>> = vec![hero(model, location)];
    items.extend(update_rows(model));
    match (&model.weather, model.day_index()) {
        (Some(forecast), Some(index)) => {
            items.extend(warnings(model, forecast));
            if let Some(chart) = chart::view(model) {
                items.push(chart);
            }
            items.push(rule());
            items.extend(days(model, forecast, index));
            items.push(rule());
            items.push(details(model, forecast, index));
        }
        _ => items.push(caption_line(waiting(model))),
    }
    items.push(rule());
    items.extend(footer(model));
    column(items)
}

fn settings_button<'a>() -> El<'a> {
    widget::button::icon(icon::from_name("emblem-system-symbolic"))
        .on_press(Message::Page(Page::Settings))
        .into()
}

fn welcome<'a>() -> El<'a> {
    column(vec![
        heading_row("Weather", false, Some(settings_button())),
        caption_line("Add a place to see its weather and forecast."),
        padded_control(
            widget::button::suggested("Add a place").on_press(Message::Page(Page::Settings)),
        )
        .into(),
    ])
}

fn waiting(model: &Model) -> String {
    match (&model.error, model.loading, &model.weather) {
        (_, true, _) => "Fetching the forecast…".to_owned(),
        (Some(error), _, _) => format!("No forecast: {error}"),
        (None, _, Some(_)) => "The forecast is out of date. A new one is on its way.".to_owned(),
        (None, _, None) => "No forecast yet.".to_owned(),
    }
}

fn white(alpha: f32) -> cosmic::theme::Text {
    cosmic::theme::Text::Color(palette::alpha(Color::WHITE, alpha))
}

fn hero<'a>(model: &'a Model, location: &'a Location) -> El<'a> {
    let units = model.config.units;
    let moment = model.moment();
    let [top, horizon] = Spec::of(model).map_or(IDLE_SKY, |spec| spec.sky());

    let mut title: Vec<El<'a>> = vec![column(vec![
        text::title4(location.name.clone()).class(white(1.0)).into(),
        text::caption(location.whereabouts())
            .class(white(0.8))
            .into(),
    ])];
    if model.config.locations.len() > 1 {
        title.push(space::horizontal().width(4).into());
        for (name, forward) in [("go-previous-symbolic", false), ("go-next-symbolic", true)] {
            title.push(
                widget::button::icon(icon::from_name(name))
                    .extra_small()
                    .on_press(Message::NextLocation(forward))
                    .into(),
            );
        }
    }

    let mut left: Vec<El<'a>> = vec![row(title).spacing(2).into()];
    left.push(space::vertical().height(Length::Fill).into());
    if let Some(moment) = moment {
        let mut lines: Vec<El<'a>> = Vec::new();
        if let Some(condition) = moment.condition {
            lines.push(
                text::body(condition.label(moment.night))
                    .class(white(1.0))
                    .into(),
            );
        }
        let mut facts: Vec<String> = Vec::new();
        if let Some(day) = model.weather.as_ref().and_then(|f| f.day_at(model.now)) {
            facts.push(format!(
                "{} / {}",
                units.temperature(day.high),
                units.temperature(day.low)
            ));
        }
        if let Some(apparent) = moment.apparent {
            facts.push(format!("Feels like {}", units.temperature(apparent)));
        }
        if !facts.is_empty() {
            lines.push(text::caption(facts.join("  ·  ")).class(white(0.85)).into());
        }
        left.push(
            row(vec![
                text::text(units.temperature(moment.temperature))
                    .size(50)
                    .class(white(1.0))
                    .into(),
                space::horizontal().width(4).into(),
                column(lines),
            ])
            .into(),
        );
    } else {
        left.push(text::body(waiting(model)).class(white(0.9)).into());
    }

    let mut content: Vec<El<'a>> = vec![
        widget::Column::with_children(left)
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
    ];
    if let Some(moment) = moment {
        content.push(
            widget::icon(icons::condition(moment.condition, moment.night))
                .size(HERO_ICON)
                .into(),
        );
    }
    let sky = gradient::Linear::new(std::f32::consts::PI)
        .add_stop(0.0, top)
        .add_stop(1.0, horizon);
    let card = widget::container(row(content))
        .padding([12, 16])
        .width(Length::Fill)
        .height(Length::Fixed(HERO_HEIGHT))
        .style(move |_| widget::container::Style {
            background: Some(Background::Gradient(sky.into())),
            border: Border {
                radius: 12.0.into(),
                ..Border::default()
            },
            ..widget::container::Style::default()
        });
    widget::container(card).padding([0, 8, 4, 8]).into()
}

fn update_rows(model: &Model) -> Vec<El<'_>> {
    let update = &model.update;
    let mut rows = Vec::new();
    if let Some(version) = model.restart_pending() {
        rows.push(
            padded_control(row(vec![
                text::body(format!("Version {version} is installed."))
                    .width(Length::Fill)
                    .into(),
                widget::button::suggested("Restart")
                    .on_press(Message::Restart)
                    .into(),
            ]))
            .into(),
        );
        return rows;
    }
    let Some(release) = &update.available else {
        return rows;
    };
    let title = format!("Version {} is available", release.version);
    match &update.kind {
        InstallKind::Script { .. } => {
            let label = if update.installing {
                "Updating…"
            } else {
                "Update"
            };
            rows.push(
                padded_control(row(vec![
                    text::body(title).width(Length::Fill).into(),
                    widget::button::suggested(label)
                        .on_press_maybe((!update.installing).then_some(Message::InstallUpdate))
                        .into(),
                ]))
                .into(),
            );
        }
        InstallKind::Repository { command } => {
            rows.push(caption_line(title));
            rows.push(caption_line(format!(
                "Your package manager brings it: {command}"
            )));
        }
        InstallKind::Other => {
            rows.push(
                padded_control(row(vec![
                    text::body(title).width(Length::Fill).into(),
                    widget::button::standard("Release notes")
                        .on_press(Message::OpenUrl(release.url.clone()))
                        .into(),
                ]))
                .into(),
            );
        }
    }
    if let Some(error) = &update.error {
        rows.push(caption_line(format!("The update failed: {error}")));
    }
    rows
}

/// A text cut to a length at a word, with an ellipsis when something is left out.
fn shortened(text: &str, length: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= length {
        return text;
    }
    let cut: String = text.chars().take(length).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end_matches([',', '.', ';', ':']))
}

fn warning_period(model: &Model, warning: &Warning) -> Option<String> {
    let when = |time| {
        format!(
            "{} {}",
            model.clock.weekday(time),
            model.clock.time(time, model.config.time_24h)
        )
    };
    match (warning.valid_from, warning.valid_to) {
        (Some(from), Some(to)) if from > model.now => {
            Some(format!("From {} to {}", when(from), when(to)))
        }
        (Some(from), None) if from > model.now => Some(format!("From {}", when(from))),
        (_, Some(to)) => Some(format!("Until {}", when(to))),
        _ => None,
    }
}

fn warnings<'a>(model: &'a Model, forecast: &'a Forecast) -> Vec<El<'a>> {
    forecast
        .warnings_at(model.now)
        .into_iter()
        .take(WARNINGS_SHOWN)
        .map(|warning| {
            let mut lines: Vec<El<'a>> = vec![text::body(warning.title()).into()];
            let mut when: Vec<String> = Vec::new();
            if warning.outlook {
                when.push("Outlook".to_owned());
            }
            when.extend(warning_period(model, warning));
            if !when.is_empty() {
                lines.push(text::caption(when.join(" · ")).into());
            }
            if !warning.text.is_empty() {
                lines.push(text::caption(shortened(&warning.text, WARNING_TEXT_LENGTH)).into());
            }
            let body = row(vec![
                glyph(Glyph::Warning(warning.level), 24),
                widget::Column::with_children(lines)
                    .width(Length::Fill)
                    .into(),
            ]);
            match &warning.url {
                Some(url) => menu_button(body)
                    .on_press(Message::OpenUrl(url.clone()))
                    .into(),
                None => padded_control(body).into(),
            }
        })
        .collect()
}

/// A bar that shows where a day's low and high lie in the range of all days.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn range_bar<'a>(day: &Day, span: (f32, f32)) -> El<'a> {
    const PARTS: f32 = 1000.0;
    const HEIGHT: f32 = 6.0;
    let width = (span.1 - span.0).max(1.0);
    let before = ((day.low - span.0) / width * PARTS).clamp(0.0, PARTS - 60.0) as u16;
    let filled = (((day.high - day.low) / width * PARTS) as u16).clamp(60, 1000 - before);
    let after = 1000 - before - filled;
    let (cool, warm) = (
        palette::temperature(day.low),
        palette::temperature(day.high),
    );
    let bar = widget::container(space::horizontal())
        .width(Length::FillPortion(filled))
        .height(Length::Fixed(HEIGHT))
        .style(move |_| widget::container::Style {
            background: Some(Background::Gradient(
                gradient::Linear::new(std::f32::consts::FRAC_PI_2)
                    .add_stop(0.0, cool)
                    .add_stop(1.0, warm)
                    .into(),
            )),
            border: Border {
                radius: (HEIGHT / 2.0).into(),
                ..Border::default()
            },
            ..widget::container::Style::default()
        });
    let mut parts: Vec<El<'a>> = Vec::new();
    if before > 0 {
        parts.push(
            space::horizontal()
                .width(Length::FillPortion(before))
                .into(),
        );
    }
    parts.push(bar.into());
    if after > 0 {
        parts.push(space::horizontal().width(Length::FillPortion(after)).into());
    }
    widget::container(widget::Row::with_children(parts))
        .width(Length::Fill)
        .style(|theme: &cosmic::Theme| widget::container::Style {
            background: Some(Background::Color(palette::alpha(
                theme.cosmic().on_bg_color().into(),
                0.12,
            ))),
            border: Border {
                radius: (HEIGHT / 2.0).into(),
                ..Border::default()
            },
            ..widget::container::Style::default()
        })
        .into()
}

fn day_name(model: &Model, index: usize, day: &Day) -> String {
    if model.today() == Some(index) {
        "Today".to_owned()
    } else {
        model.clock.weekday(day.start).to_owned()
    }
}

/// What falls on a day, when it is worth a word: the amount and the chance.
fn day_precipitation(model: &Model, day: &Day) -> Option<String> {
    let chance = day.precipitation_probability.filter(|chance| *chance >= 10);
    let amount =
        (day.precipitation >= 0.05).then(|| model.config.units.precipitation(day.precipitation));
    match (amount, chance) {
        (Some(amount), Some(chance)) => Some(format!("{amount} · {chance}%")),
        (Some(amount), None) => Some(amount),
        (None, Some(chance)) => Some(format!("{chance}%")),
        (None, None) => None,
    }
}

fn days<'a>(model: &'a Model, forecast: &'a Forecast, selected: usize) -> Vec<El<'a>> {
    let units = model.config.units;
    let span = model
        .days()
        .fold(None, |span: Option<(f32, f32)>, (_, day)| {
            Some(span.map_or((day.low, day.high), |(low, high)| {
                (low.min(day.low), high.max(day.high))
            }))
        })
        .or_else(|| forecast.temperature_span())
        .unwrap_or((0.0, 1.0));
    model
        .days()
        .map(|(index, day)| {
            let mut wet: Vec<El<'a>> = Vec::new();
            if let Some(precipitation) = day_precipitation(model, day) {
                wet.push(glyph(Glyph::Drop, 12));
                wet.push(text::caption(precipitation).into());
            }
            let parts: Vec<El<'a>> = vec![
                text::body(day_name(model, index, day)).width(52).into(),
                widget::icon(icons::condition(day.condition, false))
                    .size(24)
                    .into(),
                widget::Row::with_children(wet)
                    .spacing(4)
                    .align_y(Alignment::Center)
                    .width(104)
                    .into(),
                text::caption(units.temperature(day.low))
                    .width(30)
                    .align_x(Alignment::End)
                    .into(),
                range_bar(day, span),
                text::body(units.temperature(day.high))
                    .width(30)
                    .align_x(Alignment::End)
                    .into(),
            ];
            let chosen = index == selected;
            let button = menu_button(row(parts))
                .padding([3, 8])
                .on_press(Message::SelectDay(index));
            let marked = widget::container(button).style(move |theme: &cosmic::Theme| {
                let tint = palette::alpha(theme.cosmic().accent_color().into(), 0.16);
                widget::container::Style {
                    background: chosen.then_some(Background::Color(tint)),
                    border: Border {
                        radius: 8.0.into(),
                        ..Border::default()
                    },
                    ..widget::container::Style::default()
                }
            });
            widget::container(marked).padding([0, 8]).into()
        })
        .collect()
}

/// The strongest wind of some hours with where it comes from, and their strongest gust.
fn strongest(hours: &[Hour]) -> (Option<(f32, Option<f32>)>, Option<f32>) {
    let wind = hours
        .iter()
        .filter_map(|hour| Some((hour.wind_speed?, hour.wind_direction)))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let gust = hours
        .iter()
        .filter_map(|hour| hour.gusts)
        .max_by(f32::total_cmp);
    (wind, gust)
}

struct Tile {
    glyph: Glyph,
    label: &'static str,
    value: String,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn wind_words(model: &Model, speed: f32, direction: Option<f32>) -> String {
    let speed = model.config.units.speed(speed);
    match direction {
        Some(degrees) => {
            let wind = WINDS[usize::from(compass(degrees.rem_euclid(360.0).round() as u16))];
            format!("{wind} {speed}")
        }
        None => speed,
    }
}

fn tiles(model: &Model, forecast: &Forecast, index: usize) -> Vec<Tile> {
    let units = model.config.units;
    let Some(day) = forecast.days.get(index) else {
        return Vec::new();
    };
    let today = model.today() == Some(index);
    let moment = model.moment().filter(|_| today);
    let (strongest_wind, strongest_gust) = strongest(forecast.day_hours(index));
    let wind = moment
        .and_then(|moment| Some((moment.wind_speed?, moment.wind_direction)))
        .or(strongest_wind)
        .or(day.wind_max.map(|speed| (speed, day.wind_direction)));
    let gust = moment
        .and_then(|moment| moment.gusts)
        .or(strongest_gust)
        .or(day.gust_max);
    let time = |at| model.clock.time(at, model.config.time_24h);

    let mut tiles = Vec::new();
    if let Some((speed, direction)) = wind {
        tiles.push(Tile {
            glyph: wind_glyph(direction),
            label: if today { "Wind" } else { "Wind up to" },
            value: wind_words(model, speed, direction),
        });
    }
    if let Some(gust) = gust {
        tiles.push(Tile {
            glyph: Glyph::Gust,
            label: if today { "Gusts" } else { "Gusts up to" },
            value: units.speed(gust),
        });
    }
    tiles.push(Tile {
        glyph: Glyph::Drop,
        label: "Precipitation",
        value: units.precipitation(day.precipitation),
    });
    if let Some(sunrise) = day.sunrise {
        tiles.push(Tile {
            glyph: Glyph::Sunrise,
            label: "Sunrise",
            value: time(sunrise),
        });
    }
    if let Some(sunset) = day.sunset {
        tiles.push(Tile {
            glyph: Glyph::Sunset,
            label: "Sunset",
            value: time(sunset),
        });
    }
    if let Some(hours) = day.sunshine_hours {
        tiles.push(Tile {
            glyph: Glyph::Sunshine,
            label: "Sunshine",
            value: format!("{hours:.1} h"),
        });
    }
    if let Some(humidity) = moment.and_then(|moment| moment.humidity) {
        tiles.push(Tile {
            glyph: Glyph::Humidity,
            label: "Humidity",
            value: format!("{humidity:.0}%"),
        });
    }
    if let Some(uv) = day.uv_max {
        tiles.push(Tile {
            glyph: Glyph::Uv,
            label: "UV index",
            value: format!("{uv:.0}"),
        });
    }
    tiles
}

fn details<'a>(model: &'a Model, forecast: &'a Forecast, index: usize) -> El<'a> {
    const COLUMNS: usize = 4;
    let tiles = tiles(model, forecast, index);
    let mut heading = forecast.days.get(index).map_or_else(String::new, |day| {
        format!(
            "{}, {}",
            day_name(model, index, day),
            model.clock.date(day.start)
        )
    });
    if let Some(condition) = forecast.days.get(index).and_then(|day| day.condition) {
        heading.push_str(" · ");
        heading.push_str(condition.label(false));
    }
    let mut rows: Vec<El<'a>> = vec![text::caption_heading(heading).into()];
    for chunk in tiles.chunks(COLUMNS) {
        let mut cells: Vec<El<'a>> = chunk
            .iter()
            .map(|tile| {
                row(vec![
                    glyph(tile.glyph, 20),
                    column(vec![
                        text::caption(tile.label).into(),
                        text::body(tile.value.clone()).into(),
                    ]),
                ])
                .spacing(6)
                .width(Length::FillPortion(1))
                .into()
            })
            .collect();
        for _ in chunk.len()..COLUMNS {
            cells.push(space::horizontal().width(Length::FillPortion(1)).into());
        }
        rows.push(widget::Row::with_children(cells).spacing(6).into());
    }
    padded_control(widget::Column::with_children(rows).spacing(8)).into()
}

fn footer(model: &Model) -> Vec<El<'_>> {
    let mut rows: Vec<El<'_>> = Vec::new();
    let Some(forecast) = &model.weather else {
        rows.push(
            padded_control(row(vec![
                space::horizontal().width(Length::Fill).into(),
                refresh_button(model),
                settings_button(),
            ]))
            .into(),
        );
        return rows;
    };
    if forecast.fallback.is_some() {
        rows.push(caption_line(
            "MeteoSwiss's local forecast cannot be had right now. This is its ICON-CH model.",
        ));
    }
    if let Some(error) = &model.error {
        rows.push(caption_line(format!("Not updated: {error}")));
    }
    let status = if model.loading {
        "Updating…".to_owned()
    } else {
        format!(
            "Updated {}",
            model.clock.time(forecast.fetched_at, model.config.time_24h)
        )
    };
    rows.push(
        padded_control(row(vec![
            widget::button::link(forecast.source.credit())
                .on_press(Message::OpenUrl(forecast.source.url().to_owned()))
                .into(),
            text::caption(status)
                .width(Length::Fill)
                .align_x(Alignment::End)
                .into(),
            refresh_button(model),
            settings_button(),
        ]))
        .into(),
    );
    rows
}

fn refresh_button<'a>(model: &Model) -> El<'a> {
    widget::button::icon(icon::from_name("view-refresh-symbolic"))
        .on_press_maybe((!model.loading).then_some(Message::Refresh))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{NOON, model};

    #[test]
    fn long_texts_are_cut_at_a_word() {
        assert_eq!(shortened("  short   text ", 20), "short text");
        assert_eq!(shortened("one two three four", 10), "one two…");
        assert_eq!(shortened("one, two three", 5), "one…");
        assert_eq!(shortened("abcdefghij", 4), "abcd…");
    }

    #[test]
    fn a_days_precipitation_is_said_when_it_matters() {
        let model = model();
        let mut day = Day {
            precipitation: 1.4,
            precipitation_probability: Some(60),
            ..Day::default()
        };
        assert_eq!(
            day_precipitation(&model, &day).as_deref(),
            Some("1.4 mm · 60%")
        );
        day.precipitation_probability = Some(5);
        assert_eq!(day_precipitation(&model, &day).as_deref(), Some("1.4 mm"));
        day.precipitation = 0.0;
        assert_eq!(day_precipitation(&model, &day), None);
        day.precipitation_probability = Some(30);
        assert_eq!(day_precipitation(&model, &day).as_deref(), Some("30%"));
    }

    #[test]
    fn the_tiles_show_now_for_today_and_the_peaks_for_other_days() {
        let mut model = model();
        let forecast = model.weather.clone().unwrap();
        let today = tiles(&model, &forecast, 0);
        let labels: Vec<&str> = today.iter().map(|tile| tile.label).collect();
        assert_eq!(
            labels,
            [
                "Wind",
                "Gusts",
                "Precipitation",
                "Sunrise",
                "Sunset",
                "Humidity"
            ]
        );
        assert_eq!(today[0].value, "SW 12 km/h");
        assert_eq!(today[0].glyph, Glyph::WindFrom(225));
        assert_eq!(today[3].value, "08:00");
        assert_eq!(today[5].value, "71%");

        model.selected_day = Some(1);
        let tomorrow = tiles(&model, &forecast, 1);
        assert_eq!(tomorrow[0].label, "Wind up to");
        assert!(tomorrow.iter().all(|tile| tile.label != "Humidity"));
        assert!(tiles(&model, &forecast, 9).is_empty());
    }

    #[test]
    fn warnings_say_when_they_hold() {
        let model = model();
        let mut warning = Warning {
            kind: cosmic_weather_core::WarningKind::Wind,
            level: 3,
            text: String::new(),
            valid_from: Some(NOON - 3600),
            valid_to: Some(NOON + 7 * 3600),
            outlook: false,
            url: None,
        };
        assert_eq!(
            warning_period(&model, &warning).as_deref(),
            Some("Until Tue 18:00")
        );
        warning.valid_from = Some(NOON + 3600);
        assert_eq!(
            warning_period(&model, &warning).as_deref(),
            Some("From Tue 12:00 to Tue 18:00")
        );
        warning.valid_to = None;
        assert_eq!(
            warning_period(&model, &warning).as_deref(),
            Some("From Tue 12:00")
        );
        warning.valid_from = None;
        assert_eq!(warning_period(&model, &warning), None);
    }

    #[test]
    fn the_wait_is_explained() {
        let mut model = model();
        model.set_weather(None);
        assert_eq!(waiting(&model), "No forecast yet.");
        model.error = Some(cosmic_weather_core::Error::NoData("nothing there".into()));
        assert_eq!(waiting(&model), "No forecast: nothing there");
        model.loading = true;
        assert_eq!(waiting(&model), "Fetching the forecast…");
    }
}
