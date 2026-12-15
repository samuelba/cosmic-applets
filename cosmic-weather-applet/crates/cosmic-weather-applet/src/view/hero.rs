//! The top of the popup: the weather of the moment in large, over its sky.

use cosmic::iced::{Background, Border, Color, Length, Padding, gradient};
use cosmic::widget::{self, icon, space, text};
use cosmic_weather_core::{Location, Moment};

use super::{El, column, row};
use crate::app::Message;
use crate::icons;
use crate::model::Model;
use crate::palette;
use crate::scene::{Sky, Spec};

const HERO_HEIGHT: f32 = 140.0;
/// How large the sky behind the weather is: as wide as the popup within its margins.
pub const SKY_SIZE: (f32, f32) = (crate::app::POPUP_WIDTH - 16.0, HERO_HEIGHT);
const HERO_ICON: u16 = 88;
/// What shades the sky under the words on it.
const SCRIM: Color = Color::from_rgb8(0x06, 0x0E, 0x24);
/// The sky before any weather is known.
const IDLE_SKY: [Color; 2] = [
    Color::from_rgb8(0x3A, 0x4A, 0x66),
    Color::from_rgb8(0x6D, 0x7F, 0x9C),
];

/// What stands in place of the weather while there is none.
pub fn waiting(model: &Model) -> String {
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

/// The weather over a sky that does not move: two colours and the weather's icon.
fn still_card<'a>(model: &Model, content: Vec<El<'a>>) -> El<'a> {
    let [top, horizon] = Spec::of(model).map_or(IDLE_SKY, |spec| spec.sky());
    let sky = gradient::Linear::new(std::f32::consts::PI)
        .add_stop(0.0, top)
        .add_stop(1.0, horizon);
    widget::container(row(content))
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
        })
        .into()
}

/// Words over the sky: white, with a dark edge below so that they read on clouds too.
fn over_sky<'a>(alpha: f32, write: impl Fn(cosmic::theme::Text) -> El<'a>) -> El<'a> {
    let edge = cosmic::theme::Text::Color(palette::alpha(SCRIM, 0.5 * alpha));
    let shifted = |top: f32, left: f32| Padding {
        top,
        left,
        bottom: 1.0 - top,
        right: 1.0 - left,
    };
    cosmic::iced::widget::stack![
        widget::container(write(edge)).padding(shifted(1.0, 1.0)),
        widget::container(write(white(alpha))).padding(shifted(0.0, 0.0)),
    ]
    .into()
}

/// The most places the switcher shows a dot for; more show as a count.
const MOST_DOTS: usize = 5;

/// A button over the sky: white, with a light disc under it while the pointer is on it.
fn sky_button<'a>(content: impl Into<El<'a>>, message: Message, padding: u16) -> El<'a> {
    let look = |lit: f32| widget::button::Style {
        background: Some(Background::Color(palette::alpha(Color::WHITE, lit))),
        border_radius: 12.0.into(),
        icon_color: Some(Color::WHITE),
        text_color: Some(Color::WHITE),
        ..widget::button::Style::new()
    };
    widget::button::custom(content)
        .padding(padding)
        .class(cosmic::theme::Button::Custom {
            active: Box::new(move |_, _| look(0.0)),
            disabled: Box::new(move |_| look(0.0)),
            hovered: Box::new(move |_, _| look(0.2)),
            pressed: Box::new(move |_, _| look(0.32)),
        })
        .on_press(message)
        .into()
}

fn dot<'a>(shown: bool) -> El<'a> {
    let size = if shown { 7.0 } else { 6.0 };
    widget::container(space::horizontal().width(0))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| widget::container::Style {
            background: Some(Background::Color(palette::alpha(
                Color::WHITE,
                if shown { 0.95 } else { 0.45 },
            ))),
            border: Border {
                radius: (size / 2.0).into(),
                ..Border::default()
            },
            ..widget::container::Style::default()
        })
        .into()
}

/// The way between the saved places: arrows to either side, and where among them this one is.
fn switcher<'a>(model: &'a Model, location: &Location) -> Option<El<'a>> {
    let saved = &model.config.locations;
    if saved.len() < 2 {
        return None;
    }
    let shown = location.id();
    let place = saved.iter().position(|saved| saved.id() == shown);
    let arrow = |name: &'static str, forward: bool| {
        sky_button(
            icon::from_name(name).size(16).icon(),
            Message::NextLocation(forward),
            4,
        )
    };
    let mut parts: Vec<El<'a>> = vec![arrow("go-previous-symbolic", false)];
    if saved.len() <= MOST_DOTS {
        parts.extend(
            (0..saved.len())
                .map(|index| sky_button(dot(place == Some(index)), Message::SetActive(index), 3)),
        );
    } else {
        let count = format!("{} / {}", place.map_or(0, |index| index + 1), saved.len());
        parts.push(text::caption(count).class(white(0.95)).into());
    }
    parts.push(arrow("go-next-symbolic", true));
    let pill = widget::container(row(parts).spacing(0))
        .padding([1, 2])
        .style(|_| widget::container::Style {
            background: Some(Background::Color(palette::alpha(SCRIM, 0.38))),
            border: Border {
                radius: 14.0.into(),
                ..Border::default()
            },
            ..widget::container::Style::default()
        });
    Some(pill.into())
}

/// The place's name, and the way to the other places when there are several.
fn hero_title<'a>(model: &'a Model, location: &'a Location) -> El<'a> {
    let mut title: Vec<El<'a>> = vec![
        widget::Column::with_children(vec![
            over_sky(1.0, |class| {
                text::title4(location.name.clone()).class(class).into()
            }),
            over_sky(0.85, |class| {
                text::caption(location.whereabouts()).class(class).into()
            }),
        ])
        .width(Length::Fill)
        .into(),
    ];
    title.extend(switcher(model, location));
    row(title).align_y(cosmic::iced::Alignment::Start).into()
}

/// The temperature in large figures, with the weather in words beside it.
fn hero_reading<'a>(model: &'a Model, moment: &Moment) -> El<'a> {
    let units = model.config.units;
    let mut lines: Vec<El<'a>> = Vec::new();
    if let Some(condition) = moment.condition {
        let label = condition.label(moment.night);
        lines.push(over_sky(1.0, |class| text::body(label).class(class).into()));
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
        let facts = facts.join("  ·  ");
        lines.push(over_sky(0.9, |class| {
            text::caption(facts.clone()).class(class).into()
        }));
    }
    let temperature = units.temperature(moment.temperature);
    row(vec![
        over_sky(1.0, |class| {
            text::text(temperature.clone()).size(50).class(class).into()
        }),
        space::horizontal().width(4).into(),
        column(lines),
    ])
    .into()
}

/// The moving sky with a shade under the words, which stand on its left.
fn moving_card<'a>(sky: &Sky, words: El<'a>) -> El<'a> {
    let shade = gradient::Linear::new(std::f32::consts::FRAC_PI_2)
        .add_stop(0.0, palette::alpha(SCRIM, 0.4))
        .add_stop(0.7, palette::alpha(SCRIM, 0.0));
    let layer = |content: El<'a>| {
        widget::container(content)
            .width(Length::Fill)
            .height(Length::Fixed(HERO_HEIGHT))
    };
    cosmic::iced::widget::stack![
        widget::image(sky.frame.clone())
            .content_fit(cosmic::iced::ContentFit::Fill)
            .width(Length::Fill)
            .height(Length::Fixed(HERO_HEIGHT)),
        layer(space::horizontal().into()).style(move |_| widget::container::Style {
            background: Some(Background::Gradient(shade.into())),
            border: Border {
                radius: 12.0.into(),
                ..Border::default()
            },
            ..widget::container::Style::default()
        }),
        layer(words).padding([12, 16]),
    ]
    .into()
}

pub fn hero<'a>(model: &'a Model, location: &'a Location) -> El<'a> {
    let moment = model.moment();
    let reading = match &moment {
        Some(moment) => hero_reading(model, moment),
        None => text::body(waiting(model)).class(white(0.9)).into(),
    };
    let words: El<'a> = widget::Column::with_children(vec![
        hero_title(model, location),
        space::vertical().height(Length::Fill).into(),
        reading,
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .into();
    let card = match (&model.sky, moment) {
        (Some(sky), _) => moving_card(sky, words),
        (None, moment) => {
            let mut content = vec![words];
            if let Some(moment) = moment {
                content.push(
                    widget::icon(icons::condition(moment.condition, moment.night))
                        .size(HERO_ICON)
                        .into(),
                );
            }
            still_card(model, content)
        }
    };
    widget::container(card).padding([0, 8, 4, 8]).into()
}
