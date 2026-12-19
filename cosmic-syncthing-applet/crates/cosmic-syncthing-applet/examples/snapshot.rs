//! Draws the popup and the panel button without a window or a server, from the recorded answers
//! the core crate tests with, and saves them as pictures to look at:
//!
//! ```sh
//! cargo run -p cosmic-syncthing-applet --example snapshot -- /tmp/syncthing-snapshots
//! ```

use std::collections::HashMap;
use std::path::Path;

use cosmic::iced::core::renderer::{Headless, Style};
use cosmic::iced::core::{Event, clipboard, mouse, window};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Background, Border, Color, Length, Size};
use cosmic::widget;
use cosmic_syncthing_applet::app::{App, Fold, Message, Page};
use cosmic_syncthing_applet::config::{Config, PanelExtra, ServerConfig};
use cosmic_syncthing_applet::forms::{ServerForm, Typed};
use cosmic_syncthing_applet::servers::Runtime;
use cosmic_syncthing_applet::view;
use cosmic_syncthing_core::wire::{self, Parts};
use cosmic_syncthing_core::{
    Error, FolderState, Link, Pending, Rates, ServerState, Status, Update,
};

const POPUP_WIDTH: f32 = 360.0;
const MAX_HEIGHT: f32 = 1400.0;
const SCALE: f32 = 2.0;

const LAPTOP: &str = "BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB-BBBBBBB";

type Element<'a> = cosmic::Element<'a, Message>;

macro_rules! fixture {
    ($name:literal) => {
        wire::parse(
            $name,
            include_bytes!(concat!(
                "../../cosmic-syncthing-core/tests/fixtures/",
                $name,
                ".json"
            )),
        )
        .expect("a recorded answer")
    };
}

fn recorded() -> ServerState {
    let parts = Parts {
        status: fixture!("system_status"),
        version: fixture!("system_version"),
        config: fixture!("config"),
        summaries: HashMap::from([
            ("docs-abc12".to_owned(), fixture!("db_status_docs")),
            ("photos-xyz9".to_owned(), fixture!("db_status_photos")),
            ("music-0001".to_owned(), fixture!("db_status_music")),
        ]),
        errors: HashMap::from([
            ("music-0001".to_owned(), fixture!("folder_errors")),
            ("docs-abc12".to_owned(), fixture!("folder_errors_none")),
        ]),
        connections: Some(fixture!("connections")),
        completions: HashMap::from([(LAPTOP.to_owned(), fixture!("completion"))]),
        pending_devices: fixture!("pending_devices"),
        pending_folders: fixture!("pending_folders"),
        disk: fixture!("events_disk"),
    };
    let state = ServerState::default().apply(Update::Snapshot(Box::new(parts.into_snapshot())));
    ServerState {
        rates: Rates {
            down: 1_250_000.0,
            up: 84_000.0,
        },
        ..state
    }
}

fn up_to_date() -> ServerState {
    let mut state = recorded();
    for folder in &mut state.folders {
        folder.errors.clear();
        folder.summary.pull_errors = 0;
        folder.summary.need_bytes = 0;
        folder.summary.state = FolderState::Idle;
    }
    state.pending = Pending::default();
    state.rates = Rates::default();
    state
}

fn nas() -> ServerConfig {
    ServerConfig {
        id: "nas".to_owned(),
        name: "NAS".to_owned(),
        url: "https://nas.lan:8384".to_owned(),
        ..ServerConfig::default()
    }
}

fn app(servers: Vec<(ServerConfig, ServerState)>, open: &[Fold]) -> App {
    let config = Config {
        servers: servers.iter().map(|(server, _)| server.clone()).collect(),
        panel_extra: PanelExtra::Percent,
        ..Config::default()
    };
    let mut app = App::with_config(cosmic::app::Core::default(), config);
    for (server, state) in servers {
        app.set_state(&server.id, Runtime::showing(state, server.local));
    }
    app.toggled.extend(open.iter().cloned());
    app
}

fn one() -> App {
    app(vec![(ServerConfig::local(), recorded())], &[])
}

fn everything() -> App {
    app(
        vec![(ServerConfig::local(), recorded())],
        &[
            Fold::Devices("local".to_owned()),
            Fold::Recent("local".to_owned()),
            Fold::Errors("local".to_owned(), "music-0001".to_owned()),
        ],
    )
}

fn several() -> App {
    let down = ServerState {
        link: Link::Down(Error::Unauthorized),
        ..ServerState::default()
    };
    let office = ServerConfig {
        id: "office".to_owned(),
        name: "Office".to_owned(),
        url: "https://office.example:8384".to_owned(),
        ..ServerConfig::default()
    };
    app(
        vec![
            (ServerConfig::local(), recorded()),
            (nas(), up_to_date()),
            (office, down),
        ],
        &[Fold::Server("nas".to_owned())],
    )
}

fn settings() -> App {
    let mut app = several();
    app.page = Page::Settings;
    app
}

fn folders() -> App {
    let mut app = one();
    app.config.servers[0].hidden_folders = vec!["old-stuff".to_owned()];
    app.page = Page::Folders("local".to_owned());
    app
}

fn trust() -> App {
    let mut app = app(Vec::new(), &[]);
    app.form = Some(ServerForm {
        name: "NAS".to_owned(),
        url: "https://nas.lan:8384".to_owned(),
        key: Typed("made-up-key".to_owned()),
        offered: Some(
            "3F:A2:71:0B:5C:D8:E4:19:A6:2F:88:C3:47:B1:90:DE:55:6A:0C:F2:13:7E:B9:24:C1:68:3D:A5:F0:8B:42:9C"
                .to_owned(),
        ),
        error: Some("The server's certificate is not one that the web trusts.".to_owned()),
        ..ServerForm::default()
    });
    app.page = Page::Server;
    app
}

fn empty() -> App {
    app(Vec::new(), &[])
}

/// Draws an element at twice its size, as tall as it needs to be, and returns the pixels with
/// their width and height.
fn draw(element: Element<'_>, theme: &cosmic::Theme) -> (Vec<u8>, u32, u32) {
    let mut renderer = futures::executor::block_on(<cosmic::Renderer as Headless>::new(
        cosmic::font::default(),
        14.0.into(),
        None,
    ))
    .expect("a renderer that needs no window");
    let mut interface = UserInterface::build(
        element,
        Size::new(POPUP_WIDTH, MAX_HEIGHT),
        Cache::default(),
        &mut renderer,
    );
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
        (POPUP_WIDTH * SCALE).round() as u32,
        (MAX_HEIGHT * SCALE).round() as u32,
    );
    let pixels = renderer.screenshot(Size::new(width, height), SCALE, Color::TRANSPARENT);
    let drawn: Vec<u8> = pixels
        .chunks_exact(width as usize * 4)
        .take_while(|row| row.iter().skip(3).step_by(4).any(|alpha| *alpha > 0))
        .flatten()
        .copied()
        .collect();
    let height = u32::try_from(drawn.len() / (width as usize * 4)).unwrap_or(height);
    (drawn, width, height)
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

/// The content as the panel frames it.
fn framed(content: Element<'_>, width: Length) -> Element<'_> {
    widget::container(content)
        .width(width)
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

fn bar(statuses: &[Status], extra: Option<&str>, colored: bool) -> Element<'static> {
    let core = cosmic::app::Core::default();
    let button = view::panel::button(statuses, extra, colored, &core.applet);
    framed(button.into(), Length::Shrink)
}

/// The panel button in each state, and with one icon for each server.
fn bars() -> Element<'static> {
    let row = |colored| {
        widget::Row::with_children([
            bar(&[Status::Idle], None, colored),
            bar(&[Status::Syncing], Some("75 %"), colored),
            bar(&[Status::Paused], None, colored),
            bar(&[Status::Unreachable], None, colored),
            bar(&[Status::Error], None, colored),
        ])
        .into()
    };
    let servers = [Status::Idle, Status::Syncing, Status::Error];
    let each = widget::Row::with_children([bar(&servers, None, true), bar(&servers, None, false)]);
    widget::Column::with_children([row(true), row(false), each.into()]).into()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "snapshots".to_owned());
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;

    let pictures = [
        ("main", one()),
        ("everything", everything()),
        ("several", several()),
        ("settings", settings()),
        ("folders", folders()),
        ("trust", trust()),
        ("empty", empty()),
    ];
    for (shade, theme) in [
        ("dark", cosmic::Theme::dark()),
        ("light", cosmic::Theme::light()),
    ] {
        for (name, app) in &pictures {
            save(
                &folder.join(format!("{name}-{shade}.png")),
                &draw(framed(view::popup(app), Length::Fixed(POPUP_WIDTH)), &theme),
            )?;
        }
        save(
            &folder.join(format!("panel-{shade}.png")),
            &draw(bars(), &theme),
        )?;
    }
    println!("saved to {}", folder.display());
    Ok(())
}
