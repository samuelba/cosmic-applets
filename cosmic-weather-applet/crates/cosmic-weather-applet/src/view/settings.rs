//! The popup's settings page: the places, where forecasts come from, and how they show.

use cosmic::applet::{menu_button, padded_control};
use cosmic::iced::Length;
use cosmic::widget::{self, icon, space, text, toggler};
use cosmic_weather_core::{
    Location, PrecipitationUnit, ProviderChoice, Refresh, SpeedUnit, TemperatureUnit,
};

use super::{
    El, caption_line, choice, column, expander, heading_row, indented, named_icon, row, rule,
    toggle_line,
};
use crate::app::{Message, PROJECT_URL};
use crate::config::PanelItem;
use crate::model::{Model, Section};

/// How often a forecast can be fetched, in minutes.
const REFRESH_CHOICES: [u32; 5] = [5, 10, 15, 30, 60];
/// How many days the popup can list.
const DAY_CHOICES: [u8; 6] = [3, 5, 7, 10, 14, 16];

pub fn page(model: &Model) -> El<'_> {
    let mut items: Vec<El<'_>> = vec![heading_row("Settings", true, None)];
    items.extend(places(model));
    items.push(rule());
    items.extend(sources(model));
    items.extend(units(model));
    items.push(toggle_line(
        "24-hour clock",
        model.config.time_24h,
        Message::SetTime24h,
    ));
    items.push(rule());
    items.extend(panel_items(model));
    items.push(toggle_line(
        "Wind in the chart",
        model.config.chart_wind,
        Message::SetChartWind,
    ));
    items.push(toggle_line(
        "Sunshine in the chart",
        model.config.chart_sunshine,
        Message::SetChartSunshine,
    ));
    items.push(toggle_line(
        "Moving sky",
        model.config.animations,
        Message::SetAnimations,
    ));
    items.push(rule());
    items.push(toggle_line(
        "Look for updates",
        model.config.check_updates,
        Message::SetCheckUpdates,
    ));
    items.push(
        menu_button(row(vec![
            text::caption(format!("Weather applet {}", model.version))
                .width(Length::Fill)
                .into(),
            text::caption("Project page").into(),
        ]))
        .on_press(Message::OpenUrl(PROJECT_URL.to_owned()))
        .into(),
    );
    column(items)
}

/// What tells a place from others of its name, and whose forecast it gets.
fn about(location: &Location) -> String {
    let whereabouts = location.whereabouts();
    if location.meteoswiss_point.is_some() {
        format!("{whereabouts} · MeteoSwiss")
    } else {
        whereabouts
    }
}

fn place_lines<'a>(location: &Location) -> El<'a> {
    widget::Column::with_children(vec![
        text::body(location.name.clone()).into(),
        text::caption(about(location)).into(),
    ])
    .width(Length::Fill)
    .into()
}

fn places(model: &Model) -> Vec<El<'_>> {
    let search = &model.search;
    let mut items: Vec<El<'_>> = vec![
        padded_control(text::body("Places")).into(),
        padded_control(
            widget::search_input("A place or a Swiss postal code", search.query.as_str())
                .on_input(Message::SearchInput)
                .on_clear(Message::SearchInput(String::new())),
        )
        .into(),
    ];
    if let Some(error) = &search.error {
        items.push(indented(caption_line(format!(
            "The search failed: {error}"
        ))));
    } else if search.busy {
        items.push(indented(caption_line("Searching…")));
    } else if search.answered && search.results.is_empty() {
        items.push(indented(caption_line("Nothing found.")));
    }
    for (index, location) in search.results.iter().enumerate() {
        items.push(
            menu_button(row(vec![
                space::horizontal().width(super::INDENT).into(),
                place_lines(location),
                named_icon("list-add-symbolic"),
            ]))
            .on_press(Message::AddLocation(index))
            .into(),
        );
    }

    let saved = &model.config.locations;
    let shown = model.location().map(Location::id);
    if saved.is_empty() && search.results.is_empty() && !search.busy {
        items.push(indented(caption_line(
            "Search for a place to add it. Places in Switzerland get MeteoSwiss's local \
             forecast, the rest of the world Open-Meteo's.",
        )));
    }
    for (index, location) in saved.iter().enumerate() {
        let active = shown.as_deref() == Some(location.id().as_str());
        let mark = if active {
            named_icon("object-select-symbolic")
        } else {
            space::horizontal().width(16).into()
        };
        let select = widget::button::custom(row(vec![mark, place_lines(location)]))
            .class(cosmic::theme::Button::AppletMenu)
            .padding([4, 8])
            .width(Length::Fill)
            .on_press(Message::SetActive(index));
        let step = |name: &'static str, up: bool, possible: bool| -> El<'_> {
            widget::button::icon(icon::from_name(name))
                .on_press_maybe(possible.then_some(Message::MoveLocation(index, up)))
                .into()
        };
        items.push(
            padded_control(
                row(vec![
                    select.into(),
                    step("go-up-symbolic", true, index > 0),
                    step("go-down-symbolic", false, index + 1 < saved.len()),
                    widget::button::icon(icon::from_name("edit-delete-symbolic"))
                        .on_press(Message::RemoveLocation(index))
                        .into(),
                ])
                .spacing(2),
            )
            .padding([0, 8])
            .into(),
        );
    }
    items
}

fn provider_note(choice: ProviderChoice) -> &'static str {
    match choice {
        ProviderChoice::Auto => "MeteoSwiss in Switzerland, Open-Meteo elsewhere",
        ProviderChoice::MeteoSwiss => "MeteoSwiss wherever it has a local forecast",
        ProviderChoice::OpenMeteo => "Open-Meteo everywhere",
    }
}

fn sources(model: &Model) -> Vec<El<'_>> {
    let chosen = model.config.provider;
    let open = model.open.contains(&Section::Provider);
    let mut items = vec![expander(
        "Forecasts from",
        chosen.label().to_owned(),
        open,
        Message::Toggle(Section::Provider),
    )];
    if open {
        for choice_ in ProviderChoice::ALL {
            items.push(choice(
                provider_note(choice_),
                choice_ == chosen,
                Message::SetProvider(choice_),
            ));
        }
    }
    items.extend(days(model));
    let refresh = model.config.refresh().interval().as_secs() / 60;
    let open = model.open.contains(&Section::Refresh);
    items.push(expander(
        "Update every",
        format!("{refresh} min"),
        open,
        Message::Toggle(Section::Refresh),
    ));
    if open {
        for minutes in REFRESH_CHOICES {
            items.push(choice(
                format!("{minutes} minutes"),
                u64::from(minutes) == refresh,
                Message::SetRefresh(minutes),
            ));
        }
        items.push(indented(caption_line(format!(
            "Between {} and {} minutes; a source may ask for longer.",
            Refresh::MIN_MINUTES,
            Refresh::MAX_MINUTES
        ))));
    }
    items
}

fn units(model: &Model) -> Vec<El<'_>> {
    let units = model.config.units;
    let mut items = Vec::new();
    let mut unit = |label: &'static str,
                    section: Section,
                    value: &'static str,
                    choices: Vec<(&'static str, bool, Message)>| {
        let open = model.open.contains(&section);
        items.push(expander(
            label,
            value.to_owned(),
            open,
            Message::Toggle(section),
        ));
        if open {
            for (name, chosen, message) in choices {
                items.push(choice(name, chosen, message));
            }
        }
    };
    unit(
        "Temperature",
        Section::Temperature,
        units.temperature.label(),
        TemperatureUnit::ALL
            .into_iter()
            .map(|unit| {
                (
                    unit.label(),
                    unit == units.temperature,
                    Message::SetTemperature(unit),
                )
            })
            .collect(),
    );
    unit(
        "Wind",
        Section::Speed,
        units.speed.label(),
        SpeedUnit::ALL
            .into_iter()
            .map(|unit| (unit.label(), unit == units.speed, Message::SetSpeed(unit)))
            .collect(),
    );
    unit(
        "Precipitation",
        Section::Precipitation,
        units.precipitation.label(),
        PrecipitationUnit::ALL
            .into_iter()
            .map(|unit| {
                (
                    unit.label(),
                    unit == units.precipitation,
                    Message::SetPrecipitation(unit),
                )
            })
            .collect(),
    );
    items
}

fn days(model: &Model) -> Vec<El<'_>> {
    let chosen = model.config.forecast_days;
    let open = model.open.contains(&Section::Days);
    let mut items = vec![expander(
        "Days ahead",
        format!("{chosen} days"),
        open,
        Message::Toggle(Section::Days),
    )];
    if open {
        for days in DAY_CHOICES {
            items.push(choice(
                format!("{days} days"),
                days == chosen,
                Message::SetForecastDays(days),
            ));
        }
        items.push(indented(caption_line(
            "As many as the source forecasts: MeteoSwiss 6 days, Open-Meteo up to 16.",
        )));
    }
    items
}

/// The panel's items: those shown in their order, then the rest.
pub fn listed(shown: &[PanelItem]) -> Vec<PanelItem> {
    let mut items = shown.to_vec();
    items.extend(
        PanelItem::ALL
            .into_iter()
            .filter(|item| !shown.contains(item)),
    );
    items
}

fn panel_items(model: &Model) -> Vec<El<'_>> {
    let shown = &model.config.panel_items;
    let open = model.open.contains(&Section::PanelItems);
    let summary = match shown.len() {
        0 => "Nothing".to_owned(),
        1 => shown[0].label().to_owned(),
        count => format!("{count} items"),
    };
    let mut items = vec![expander(
        "The panel shows",
        summary,
        open,
        Message::Toggle(Section::PanelItems),
    )];
    if !open {
        return items;
    }
    for item in listed(shown) {
        let place = shown.iter().position(|other| *other == item);
        let step = |name: &'static str, earlier: bool, possible: bool| -> El<'_> {
            widget::button::icon(icon::from_name(name))
                .on_press_maybe(possible.then_some(Message::MoveItem(item, earlier)))
                .into()
        };
        let mut parts: Vec<El<'_>> = vec![
            space::horizontal().width(super::INDENT).into(),
            text::body(item.label()).width(Length::Fill).into(),
        ];
        if let Some(place) = place {
            parts.push(step("go-up-symbolic", true, place > 0));
            parts.push(step("go-down-symbolic", false, place + 1 < shown.len()));
        }
        parts.push(
            toggler(place.is_some())
                .on_toggle(move |on| Message::ShowItem(item, on))
                .into(),
        );
        items.push(padded_control(row(parts)).into());
    }
    items.push(indented(caption_line(
        "A panel at the side of the screen shows the icon and the temperature only.",
    )));
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_items_come_first_in_their_order() {
        let items = listed(&[PanelItem::Wind, PanelItem::Icon]);
        assert_eq!(items[..2], [PanelItem::Wind, PanelItem::Icon]);
        assert_eq!(items.len(), PanelItem::ALL.len());
        assert_eq!(listed(&[]), PanelItem::ALL);
    }

    #[test]
    fn a_place_says_whose_forecast_it_gets() {
        let mut place = Location {
            name: "Zürich".into(),
            region: "8052".into(),
            country: "Switzerland".into(),
            meteoswiss_point: Some(805_200),
            ..Location::default()
        };
        assert_eq!(about(&place), "8052, Switzerland · MeteoSwiss");
        place.meteoswiss_point = None;
        assert_eq!(about(&place), "8052, Switzerland");
        for choice in ProviderChoice::ALL {
            assert!(!provider_note(choice).is_empty());
        }
    }
}
