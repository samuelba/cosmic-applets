//! Draws the popup and the panel button without a window, from recorded forecasts, and saves
//! them as pictures to look at:
//!
//! ```sh
//! cargo run -p cosmic-weather-applet --example snapshot -- /tmp/weather-snapshots
//! ```

use std::path::Path;

use cosmic::iced::core::renderer::{Headless, Style};
use cosmic::iced::core::{Event, clipboard, mouse, window};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Background, Border, Color, Length, Size};
use cosmic::widget;
use cosmic_weather_applet::app::{Message, POPUP_WIDTH};
use cosmic_weather_applet::config::{Config, PanelItem};
use cosmic_weather_applet::model::{Demo, Model, Page, Section};
use cosmic_weather_applet::view;
use cosmic_weather_core::{Condition, Forecast, Location, Source, Units, UnixTime};

const ZURICH: &[u8] = include_bytes!("../../cosmic-weather-meteoswiss/tests/fixtures/zurich.json");
const DAVOS: &[u8] = include_bytes!("../../cosmic-weather-meteoswiss/tests/fixtures/davos.json");
const NEW_YORK: &[u8] =
    include_bytes!("../../cosmic-weather-openmeteo/tests/fixtures/new_york.json");
/// When the forecasts were recorded: 15 December 2026, 14:40 UTC.
const RECORDED: UnixTime = 1_797_345_600;
const SCALE: f32 = 2.0;

type Element<'a> = cosmic::Element<'a, Message>;

/// Draws an element at twice its size and returns the pixels with their width and height.
fn draw(element: Element<'_>, size: Size, theme: &cosmic::Theme) -> (Vec<u8>, u32, u32) {
    let mut renderer = futures::executor::block_on(<cosmic::Renderer as Headless>::new(
        cosmic::font::default(),
        14.0.into(),
        None,
    ))
    .expect("a renderer that needs no window");
    let mut interface = UserInterface::build(element, size, Cache::default(), &mut renderer);
    let mut messages: Vec<Message> = Vec::new();
    let redraw = Event::Window(window::Event::RedrawRequested(std::time::Instant::now()));
    let _ = interface.update(
        &[redraw],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let ink: Color = theme.cosmic().on_bg_color().into();
    interface.draw(
        &mut renderer,
        theme,
        &Style {
            icon_color: ink,
            text_color: ink,
            scale_factor: f64::from(SCALE),
        },
        mouse::Cursor::Unavailable,
    );
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (width, height) = (
        (size.width * SCALE).round() as u32,
        (size.height * SCALE).round() as u32,
    );
    let pixels = renderer.screenshot(Size::new(width, height), SCALE, Color::TRANSPARENT);
    (pixels, width, height)
}

fn save(path: &Path, (pixels, width, height): &(Vec<u8>, u32, u32)) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, *width, *height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(())
}

/// The popup as the panel frames it.
fn framed(content: Element<'_>) -> Element<'_> {
    widget::container(content)
        .width(Length::Fixed(POPUP_WIDTH))
        .style(|theme: &cosmic::Theme| {
            let cosmic = theme.cosmic();
            widget::container::Style {
                text_color: Some(cosmic.on_bg_color().into()),
                icon_color: Some(cosmic.on_bg_color().into()),
                background: Some(Background::Color(cosmic.bg_color().into())),
                border: Border {
                    radius: cosmic.corner_radii.radius_m.into(),
                    width: 1.0,
                    color: cosmic.bg_divider().into(),
                },
                ..widget::container::Style::default()
            }
        })
        .into()
}

fn place(name: &str, region: &str, country: &str, code: &str, point: Option<u32>) -> Location {
    Location {
        name: name.to_owned(),
        region: region.to_owned(),
        country: country.to_owned(),
        country_code: code.to_owned(),
        meteoswiss_point: point,
        ..Location::default()
    }
}

fn model(forecast: Forecast, location: Location, now: UnixTime) -> Model {
    let config = Config {
        units: Units::of_country(&location.country_code),
        locations: vec![
            location,
            place("Davos Platz", "7270", "Switzerland", "CH", Some(727_000)),
        ],
        ..Config::default()
    };
    let mut model = Model::new(config, now);
    model.set_weather(Some(forecast));
    model.scene_time = 6.0;
    model.show_sky(true, view::SKY_SIZE, SCALE, false);
    model
}

fn swiss(json: &[u8]) -> Forecast {
    cosmic_weather_meteoswiss::parse(json, RECORDED, None).expect("a recorded forecast")
}

fn popup(model: &Model, theme: &cosmic::Theme, height: f32) -> (Vec<u8>, u32, u32) {
    draw(
        framed(view::popup(model)),
        Size::new(POPUP_WIDTH, height),
        theme,
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "snapshots".to_owned());
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    let (dark, light) = (cosmic::Theme::dark(), cosmic::Theme::light());
    let zurich = || place("Zürich", "8052", "Switzerland", "CH", Some(805_200));

    let now = model(swiss(ZURICH), zurich(), RECORDED);
    save(&folder.join("zurich-dark.png"), &popup(&now, &dark, 1000.0))?;
    save(
        &folder.join("zurich-light.png"),
        &popup(&now, &light, 1000.0),
    )?;

    let mut tomorrow = model(swiss(ZURICH), zurich(), RECORDED);
    tomorrow.selected_day = Some(2);
    save(
        &folder.join("zurich-later.png"),
        &popup(&tomorrow, &dark, 1000.0),
    )?;

    let mut bare = model(swiss(ZURICH), zurich(), RECORDED);
    bare.config.chart_wind = false;
    bare.config.chart_sunshine = false;
    save(
        &folder.join("zurich-bare-chart.png"),
        &popup(&bare, &dark, 1000.0),
    )?;

    let davos = model(
        swiss(DAVOS),
        place("Davos Platz", "7270", "Switzerland", "CH", Some(727_000)),
        RECORDED,
    );
    save(
        &folder.join("davos-dark.png"),
        &popup(&davos, &dark, 1000.0),
    )?;

    let abroad = cosmic_weather_openmeteo::parse(NEW_YORK, RECORDED, Source::OpenMeteo)?;
    let new_york = model(
        abroad,
        place("New York", "New York", "United States", "US", None),
        RECORDED,
    );
    save(
        &folder.join("new-york-light.png"),
        &popup(&new_york, &light, 1000.0),
    )?;

    let mut settings = model(swiss(ZURICH), zurich(), RECORDED);
    settings.page = Page::Settings;
    settings.open.insert(Section::PanelItems);
    settings.open.insert(Section::Temperature);
    settings.open.insert(Section::Days);
    save(
        &folder.join("settings-dark.png"),
        &popup(&settings, &dark, 1700.0),
    )?;

    let empty = Model::new(Config::default(), RECORDED);
    save(&folder.join("empty-dark.png"), &popup(&empty, &dark, 160.0))?;

    for condition in Condition::ALL {
        for night in [false, true] {
            let mut demo = model(swiss(ZURICH), zurich(), RECORDED);
            demo.demo = Some(Demo { condition, night });
            demo.show_sky(true, view::SKY_SIZE, SCALE, false);
            let name = format!("{condition:?}-{}.png", if night { "night" } else { "day" });
            std::fs::create_dir_all(folder.join("scene"))?;
            save(
                &folder.join("scene").join(name),
                &popup(&demo, &dark, 170.0),
            )?;
        }
    }

    let mut busy = model(swiss(ZURICH), zurich(), RECORDED);
    busy.config.panel_items = vec![
        PanelItem::Icon,
        PanelItem::Temperature,
        PanelItem::RainProbability,
        PanelItem::Wind,
        PanelItem::NextSunEvent,
    ];
    let applet = cosmic::applet::Context::default();
    for (name, theme) in [("panel-dark.png", &dark), ("panel-light.png", &light)] {
        let button: Element<'_> = widget::container(view::panel::button(&busy, &applet))
            .style(|theme: &cosmic::Theme| widget::container::Style {
                background: Some(Background::Color(theme.cosmic().bg_color().into())),
                text_color: Some(theme.cosmic().on_bg_color().into()),
                ..widget::container::Style::default()
            })
            .width(Length::Fill)
            .into();
        save(
            &folder.join(name),
            &draw(button, Size::new(300.0, 36.0), theme),
        )?;
    }
    println!("saved to {}", folder.display());
    Ok(())
}
