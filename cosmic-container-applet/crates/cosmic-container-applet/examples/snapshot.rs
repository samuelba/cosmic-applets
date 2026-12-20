//! Draws the popup and the panel button without a window or an engine, from the recorded answers
//! the core crate tests with, and saves them as pictures to look at:
//!
//! ```sh
//! cargo run -p cosmic-container-applet --example snapshot -- /tmp/container-snapshots
//! ```

use std::path::Path;

use cosmic::iced::core::renderer::{Headless, Style};
use cosmic::iced::core::{Event as UiEvent, clipboard, mouse, window};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Background, Border, Color, Length, Size};
use cosmic::widget;
use cosmic_container_applet::app::{App, Ask, Fold, Message, Note, Page, Section, Target};
use cosmic_container_applet::config::Config;
use cosmic_container_applet::engines::Runtime;
use cosmic_container_applet::icons::Look;
use cosmic_container_applet::view;
use cosmic_container_core::wire::{self, Df, Inspect};
use cosmic_container_core::{
    Action, Container, Disk, Engine, EngineState, Error, Event, Exit, Health, Kind, State, Update,
    Usage,
};
use jiff::Timestamp;

const POPUP_WIDTH: f32 = 360.0;
const MAX_HEIGHT: f32 = 1600.0;
const SCALE: f32 = 2.0;
const NOW: &str = "2026-12-19T20:00:00Z";

type Element<'a> = cosmic::Element<'a, Message>;

macro_rules! fixture {
    ($name:literal) => {
        include_bytes!(concat!(
            "../../cosmic-container-core/tests/fixtures/",
            $name,
            ".json"
        ))
    };
}

fn inspected(engine: Engine, bytes: &[u8]) -> Container {
    let inspect: Inspect = wire::parse("inspect", bytes).expect("a recorded answer");
    Container::from_inspect(engine, inspect)
}

fn now() -> Timestamp {
    NOW.parse().expect("a time")
}

fn hours_ago(hours: i64) -> Timestamp {
    Timestamp::from_second(now().as_second() - hours * 3600).expect("a time")
}

/// A container like the recorded web one, under another name.
fn like(base: &Container, name: &str, kind: Kind, state: State) -> Container {
    Container {
        id: format!("{name}-id"),
        name: name.to_owned(),
        kind,
        state,
        health: Health::None,
        ports: Vec::new(),
        addresses: Vec::new(),
        ..base.clone()
    }
}

fn compose(project: &str, service: &str, depends_on: &[&str]) -> Kind {
    Kind::Compose {
        project: project.to_owned(),
        service: service.to_owned(),
        depends_on: depends_on.iter().map(|s| (*s).to_owned()).collect(),
    }
}

fn docker() -> Runtime {
    let web = inspected(Engine::Docker, fixture!("inspect_web"));
    let stopped_box = inspected(Engine::Docker, fixture!("inspect_box"));
    let mut work_box = like(&web, "work", Kind::Distrobox, State::Running);
    "registry.fedoraproject.org/fedora-toolbox:43".clone_into(&mut work_box.image);
    work_box.started = Some(hours_ago(26));
    let db = like(
        &web,
        "shop-db-1",
        compose("shop", "db", &[]),
        State::Running,
    );
    let cache = like(
        &web,
        "shop-cache-1",
        compose("shop", "cache", &[]),
        State::Running,
    );
    let mut docs = like(
        &web,
        "docs-site-1",
        compose("docs", "site", &[]),
        State::Exited,
    );
    docs.exit = Exit::default();
    docs.finished = Some(hours_ago(50));
    let mut crashed = like(&web, "nightly-job", Kind::Plain, State::Exited);
    crashed.exit = Exit {
        code: 1,
        ..Exit::default()
    };
    crashed.finished = Some(hours_ago(1));
    let usage = [
        (web.id.clone(), 2.1, 38_000_000),
        (db.id.clone(), 0.4, 412_000_000),
        (cache.id.clone(), 0.1, 9_400_000),
        (work_box.id.clone(), 0.0, 122_000_000),
    ];
    let crash = Event {
        id: crashed.id.clone(),
        name: crashed.name.clone(),
        action: Action::Die { code: Some(1) },
        time: now().as_second(),
    };
    let containers = vec![web, stopped_box, work_box, db, cache, docs, crashed];
    let mut state = EngineState::default().apply(Update::Snapshot {
        version: "29.1.2".to_owned(),
        containers,
    });
    for (id, cpu, memory) in usage {
        let usage = Usage {
            cpu: Some(cpu),
            memory,
            memory_limit: 0,
        };
        state.usage.insert(id, usage);
    }
    let df: Df = wire::parse("df", fixture!("df_docker")).expect("a recorded answer");
    state.disk = Some(Disk::from_df(&df));
    let mut runtime = Runtime::showing(Engine::Docker, state);
    runtime.apply(Update::Event(crash));
    runtime
}

fn podman_off() -> Runtime {
    let state = EngineState::default().apply(Update::Down(Error::Missing(
        "Podman's socket is off.".to_owned(),
    )));
    Runtime::showing(Engine::Podman, state)
}

fn podman() -> Runtime {
    let toolbox = inspected(Engine::Podman, fixture!("inspect_podman_created"));
    let state = EngineState::default().apply(Update::Snapshot {
        version: "5.8.1".to_owned(),
        containers: vec![toolbox],
    });
    Runtime::showing(Engine::Podman, state)
}

fn app(runtimes: Vec<Runtime>, open: &[Fold]) -> App {
    let config = Config {
        pinned: vec!["shop".to_owned()],
        ..Config::default()
    };
    let mut app = App::with_config(cosmic::app::Core::default(), config);
    app.clock = Some(now());
    for runtime in runtimes {
        app.set_runtime(runtime);
    }
    app.toggled.extend(open.iter().cloned());
    app
}

fn main_page() -> App {
    app(vec![docker(), podman_off()], &[])
}

fn opened() -> App {
    let web = inspected(Engine::Docker, fixture!("inspect_web"));
    app(
        vec![docker(), podman()],
        &[
            Fold::Stack(Engine::Docker, "shop".to_owned()),
            Fold::Container(Engine::Docker, web.id),
            Fold::Stopped(Section::Boxes),
            Fold::Stopped(Section::Others),
        ],
    )
}

fn stack() -> App {
    app(
        vec![docker(), podman()],
        &[Fold::Stack(Engine::Docker, "shop".to_owned())],
    )
}

fn asking() -> App {
    let mut app = main_page();
    app.ask = Some(Ask::Prune(Engine::Docker));
    app.notes.insert(
        Target::All,
        Note {
            text: "The engine answered 500: cannot stop shop-db-1".to_owned(),
            problem: true,
        },
    );
    app
}

fn cleaning() -> App {
    let mut app = main_page();
    app.busy.insert(Target::Engine(Engine::Docker), 1);
    app
}

fn settings() -> App {
    let mut app = app(vec![docker(), podman()], &[]);
    app.page = Page::Settings;
    app
}

fn listed() -> App {
    let mut app = settings();
    app.config.hidden = vec!["docs".to_owned(), "old-thing".to_owned()];
    app.page = Page::Listed;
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
    let redraw = UiEvent::Window(window::Event::RedrawRequested(std::time::Instant::now()));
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

fn bar(look: Look, count: Option<usize>, colored: bool) -> Element<'static> {
    let core = cosmic::app::Core::default();
    let button = view::panel::button(look, count, colored, &core.applet);
    framed(button.into(), Length::Shrink)
}

/// The panel button in each state, colored and not.
fn bars() -> Element<'static> {
    let row = |colored| {
        widget::Row::with_children([
            bar(Look::Running, Some(4), colored),
            bar(Look::Idle, Some(0), colored),
            bar(Look::Problem, Some(3), colored),
            bar(Look::Offline, None, colored),
        ])
        .into()
    };
    widget::Column::with_children([row(true), row(false)]).into()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "snapshots".to_owned());
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;

    let pictures = [
        ("main", main_page()),
        ("opened", opened()),
        ("stack", stack()),
        ("asking", asking()),
        ("cleaning", cleaning()),
        ("settings", settings()),
        ("listed", listed()),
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
