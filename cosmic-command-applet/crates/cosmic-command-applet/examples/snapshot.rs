//! Draws the popup, the panel button and the editor without a window, from a made-up menu, and
//! saves them as pictures to look at:
//!
//! ```sh
//! cargo run -p cosmic-command-applet --example snapshot -- /tmp/command-snapshots
//! ```

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use cosmic::Application as _;
use cosmic::iced::core::renderer::{Headless, Style};
use cosmic::iced::core::{Event as UiEvent, clipboard, mouse, window};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Background, Border, Color, Length, Size};
use cosmic::widget;
use cosmic_command_applet::app::{App, Message, Page};
use cosmic_command_applet::config::Config;
use cosmic_command_applet::editor::draft::{Change, Text};
use cosmic_command_applet::editor::picker::{self, Picking};
use cosmic_command_applet::editor::{self, Editor, Trial};
use cosmic_command_applet::icons::Look;
use cosmic_command_applet::view;
use cosmic_command_core::{
    Command, Item, Kind, Live, Menu, Open, Outcome, Run, Tint, Toggle, ToggleState,
};

const POPUP_WIDTH: f32 = 360.0;
const EDITOR: Size = Size::new(980.0, 700.0);
const MAX_HEIGHT: f32 = 1600.0;
const SCALE: f32 = 2.0;

type Element<'a> = cosmic::Element<'a, Message>;

fn command(label: &str, icon: &str, run: &str, set: impl FnOnce(&mut Command)) -> Item {
    let mut item = Item::command(label, run).with_icon(icon);
    if let Kind::Command(command) = &mut item.kind {
        set(command);
    }
    item
}

fn toggle(label: &str, icon: &str) -> Item {
    Item::toggle(
        label,
        Toggle {
            on: "true".into(),
            off: "true".into(),
            state: ToggleState::Check {
                command: "true".into(),
                every: 10,
            },
        },
    )
    .with_icon(icon)
}

fn menu() -> Menu {
    let mut bookmarks = Item::submenu(
        "Bookmarks",
        vec![
            Item::open(
                "Pull requests",
                Open::Url("https://github.com/pulls".into()),
            )
            .with_icon("web-browser-symbolic"),
            Item::open("Grafana", Open::Url("http://localhost:3000".into()))
                .with_icon("utilities-system-monitor-symbolic"),
        ],
    )
    .with_icon("user-bookmarks-symbolic");
    if let Kind::Submenu { inline, .. } = &mut bookmarks.kind {
        *inline = true;
    }
    let mut vpn = toggle("VPN", "network-vpn-symbolic");
    vpn.live = Some(Live {
        command: "nmcli".into(),
        every: 30,
    });
    vpn.tint = Some(Tint::Accent);
    let mut deploy = command(
        "Deploy to staging",
        "send-to-symbolic",
        "make deploy",
        |_| {},
    );
    deploy.tooltip = Some("make deploy in ~/projects/shop".into());
    let mut menu = Menu {
        items: vec![
            Item::open("Projects", Open::Path("~/projects".into())).with_icon("folder-symbolic"),
            command(
                "Terminal",
                "utilities-terminal-symbolic",
                "exec $SHELL",
                |c| {
                    c.terminal = true;
                },
            ),
            command(
                "Build the docs",
                "document-properties-symbolic",
                "make docs",
                |_| {},
            ),
            deploy,
            Item::separator("Network"),
            vpn,
            toggle("Do not disturb", "notification-disabled-symbolic"),
            Item::separator(""),
            Item::submenu(
                "System",
                vec![
                    command("Update", "software-update-available-symbolic", "x", |c| {
                        c.terminal = true;
                        c.hold = true;
                    }),
                    command("Free space", "drive-harddisk-system-symbolic", "df", |_| {}),
                    Item::separator("Session"),
                    {
                        let mut reboot = command("Reboot", "system-reboot-symbolic", "x", |c| {
                            c.confirm = true;
                        });
                        reboot.tint = Some(Tint::Destructive);
                        reboot
                    },
                ],
            )
            .with_icon("applications-system-symbolic"),
            bookmarks,
            Item::open(
                "Copy my e-mail address",
                Open::Copy("me@example.org".into()),
            )
            .with_icon("edit-copy-symbolic"),
        ],
    };
    menu.assign_ids();
    menu
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(0))
}

fn run(id: &str, label: &str, outcome: Outcome, minutes_ago: i64, ms: u64) -> Run {
    Run {
        item_id: id.into(),
        label: label.into(),
        started_ms: now_ms() - minutes_ago * 60_000,
        duration_ms: ms,
        outcome,
        stdout: String::new(),
        stderr: String::new(),
    }
}

fn failed_deploy() -> Run {
    let mut deploy = run(
        "deploy-to-staging",
        "Deploy to staging",
        Outcome::Exited(2),
        0,
        4_300,
    );
    deploy.stdout = "Building shop 1.4.2…\nPushing image registry.local/shop:1.4.2\n".into();
    deploy.stderr =
        "error: the registry answered 401 Unauthorized\nmake: *** [Makefile:12: deploy] Error 2\n"
            .into();
    deploy
}

fn app() -> App {
    let mut app = App::with_config(cosmic::app::Core::default(), Config::default());
    app.set_menu(menu(), Vec::new());
    app.toggles.insert("vpn".into(), true);
    app.labels.insert("vpn".into(), "VPN · work".into());
    app
}

fn main_page() -> App {
    let mut app = app();
    app.show_running("build-the-docs");
    app.show_note(&failed_deploy());
    app.unfolded.insert("bookmarks".into());
    app
}

fn keyboard() -> App {
    let mut app = app();
    app.highlight = Some(2);
    app
}

fn submenu() -> App {
    let mut app = app();
    app.stack = vec!["system".into()];
    app.ask = Some("system/reboot".into());
    app.show_note(&{
        let mut space = run("system/free-space", "Free space", Outcome::Exited(0), 0, 80);
        space.stdout = "212G\n".into();
        space
    });
    app
}

fn search() -> App {
    let mut app = app();
    app.query = "up".into();
    app.highlight = Some(0);
    app
}

fn output() -> App {
    let mut app = app();
    app.page = Page::Output;
    app.output = Some(Box::new(failed_deploy()));
    app
}

fn history() -> App {
    let mut app = app();
    app.page = Page::History;
    app.history = [
        failed_deploy(),
        run(
            "build-the-docs",
            "Build the docs",
            Outcome::Exited(0),
            12,
            9_100,
        ),
        run("system/update", "Update", Outcome::Handed, 95, 0),
        run("vpn", "VPN", Outcome::Exited(0), 180, 640),
        run(
            "system/free-space",
            "Free space",
            Outcome::TimedOut,
            1_500,
            30_000,
        ),
    ]
    .into();
    app
}

fn settings() -> App {
    let mut app = app();
    app.page = Page::Settings;
    app.menu_path = Some("/home/you/.config/cosmic-command-applet/menu.toml".into());
    app.config.panel_command = "date +%H:%M".into();
    app
}

fn broken() -> App {
    let mut app = app();
    app.menu_error = Some("Line 14, column 7: invalid string, expected `\"`".into());
    app.warnings = vec!["VPN: the key “colour” is not known and is left out".into()];
    app
}

fn empty() -> App {
    App::with_config(cosmic::app::Core::default(), Config::default())
}

/// Draws an element at twice its size, as tall as it needs to be, and returns the pixels with
/// their width and height.
fn draw<M>(
    element: cosmic::Element<'_, M>,
    theme: &cosmic::Theme,
    size: Size,
) -> (Vec<u8>, u32, u32) {
    let mut renderer = futures::executor::block_on(<cosmic::Renderer as Headless>::new(
        cosmic::font::default(),
        14.0.into(),
        None,
    ))
    .expect("a renderer that needs no window");
    let mut interface = UserInterface::build(element, size, Cache::default(), &mut renderer);
    let mut messages: Vec<M> = Vec::new();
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
        (size.width * SCALE).round() as u32,
        (size.height * SCALE).round() as u32,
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
fn framed<M: 'static>(content: cosmic::Element<'_, M>, width: Length) -> cosmic::Element<'_, M> {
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

fn bar(look: Look, text: Option<&str>, colored: bool) -> Element<'static> {
    let core = cosmic::app::Core::default();
    let button = view::panel::button(look, text.map(str::to_owned), colored, "", &core.applet);
    framed(button.into(), Length::Shrink)
}

/// The panel button in each look, colored and not.
fn bars() -> Element<'static> {
    let row = |colored| {
        widget::Row::with_children([
            bar(Look::Idle, None, colored),
            bar(Look::Running, None, colored),
            bar(Look::Failed, None, colored),
            bar(Look::Idle, Some("12:00"), colored),
        ])
        .into()
    };
    widget::Column::with_children([row(true), row(false)]).into()
}

fn editor() -> Editor {
    let path = Path::new("/home/you/.config/cosmic-command-applet/menu.toml").to_owned();
    Editor::with_menu(cosmic::app::Core::default(), menu(), Some(path))
}

/// The editor on the command that failed, with its variables and a try.
fn editor_command() -> Editor {
    let mut editor = editor();
    editor.draft.select(Some(vec![3]));
    for (row, (key, value)) in [("REGISTRY", "registry.local"), ("TAG", "1.4.2")]
        .into_iter()
        .enumerate()
    {
        editor.draft.change(Change::AddEnv);
        editor
            .draft
            .change(Change::Text(Text::EnvKey(row), key.into()));
        editor
            .draft
            .change(Change::Text(Text::EnvValue(row), value.into()));
    }
    editor.tried = Some((
        vec![3],
        Trial::Item,
        "Failed with 2 · 4.3 s\nerror: the registry answered 401 Unauthorized".into(),
    ));
    editor
}

/// The editor on the toggle with a live label, after its check was tested.
fn editor_toggle() -> Editor {
    let mut editor = editor();
    editor.draft.select(Some(vec![5]));
    editor.tried = Some((vec![5], Trial::Check, "On: the check ends with 0.".into()));
    editor
}

/// The editor adding an item to a submenu.
fn editor_adding() -> Editor {
    let mut editor = editor();
    editor.draft.select(Some(vec![8, 3]));
    editor.adding = true;
    editor
}

/// The icon picker, with this computer's icons.
fn editor_icons() -> Editor {
    let mut editor = editor();
    editor.draft.select(Some(vec![0]));
    editor.picking = Some(Picking::Icon);
    editor.query = "folder".into();
    editor.icon_names = Some(std::sync::Arc::new(picker::icon_names(
        &picker::icon_folders(),
    )));
    editor
}

/// The editor's window: its header's buttons over what it shows.
fn window(editor: &Editor) -> cosmic::Element<'_, editor::Message> {
    let mut header = vec![
        widget::text::heading("Edit the menu")
            .width(Length::Fill)
            .into(),
    ];
    header.extend(editor.header_end());
    let content = widget::Column::with_children([
        widget::Row::with_children(header)
            .spacing(8)
            .padding(8)
            .align_y(cosmic::iced::Alignment::Center)
            .into(),
        editor.view(),
    ]);
    framed(
        widget::container(content).height(Length::Fill).into(),
        Length::Fill,
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "snapshots".to_owned());
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;

    let pictures = [
        ("main", main_page()),
        ("keyboard", keyboard()),
        ("submenu", submenu()),
        ("search", search()),
        ("output", output()),
        ("history", history()),
        ("settings", settings()),
        ("broken", broken()),
        ("empty", empty()),
    ];
    let editors = [
        ("command", editor_command()),
        ("toggle", editor_toggle()),
        ("adding", editor_adding()),
        ("icons", editor_icons()),
    ];
    for (shade, theme) in [
        ("dark", cosmic::Theme::dark()),
        ("light", cosmic::Theme::light()),
    ] {
        for (name, app) in &pictures {
            save(
                &folder.join(format!("{name}-{shade}.png")),
                &draw(
                    framed(view::popup(app), Length::Fixed(POPUP_WIDTH)),
                    &theme,
                    Size::new(POPUP_WIDTH, MAX_HEIGHT),
                ),
            )?;
        }
        save(
            &folder.join(format!("panel-{shade}.png")),
            &draw(bars(), &theme, Size::new(POPUP_WIDTH, MAX_HEIGHT)),
        )?;
        save(
            &folder.join(format!("overlay-{shade}.png")),
            &draw(
                view::overlay(&pictures[0].1),
                &theme,
                Size::new(900.0, 640.0),
            ),
        )?;
        for (name, editor) in &editors {
            save(
                &folder.join(format!("editor-{name}-{shade}.png")),
                &draw(window(editor), &theme, EDITOR),
            )?;
        }
    }
    println!("saved to {}", folder.display());
    Ok(())
}
