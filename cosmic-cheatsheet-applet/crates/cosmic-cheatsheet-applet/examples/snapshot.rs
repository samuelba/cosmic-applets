//! Draws the popup and the panel button without a window, from made-up shortcuts, and saves them
//! as pictures to look at:
//!
//! ```sh
//! cargo run -p cosmic-cheatsheet-applet --example snapshot -- /tmp/cheatsheet-snapshots
//! ```

use std::path::Path;
use std::str::FromStr;

use cosmic::iced::core::renderer::{Headless, Style};
use cosmic::iced::core::{Event as UiEvent, clipboard, mouse, window};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Background, Border, Color, Length, Size};
use cosmic::widget;
use cosmic_cheatsheet_applet::app::{
    App, Conflict, Draft, Message, NewCommand, POPUP_WIDTH, Page, Target,
};
use cosmic_cheatsheet_applet::config::Config;
use cosmic_cheatsheet_applet::shortcuts::Loaded;
use cosmic_cheatsheet_applet::view;
use cosmic_cheatsheet_core::action::System;
use cosmic_cheatsheet_core::{Action, Binding, Note, Source};

const DEFAULTS: &str = include_str!("../../cosmic-cheatsheet-core/tests/fixtures/defaults.ron");
const CUSTOM: &str = include_str!("../../cosmic-cheatsheet-core/tests/fixtures/custom.ron");
const SYSTEM: &str = include_str!("../../cosmic-cheatsheet-core/tests/fixtures/system_actions.ron");
const MAX_HEIGHT: f32 = 1600.0;
const SCALE: f32 = 2.0;

fn notes() -> Vec<Note> {
    vec![
        Note {
            app: "Firefox".into(),
            title: "Reopen a closed tab".into(),
            keys: "Ctrl+Shift+T".into(),
        },
        Note {
            app: "VS Code".into(),
            title: "Command palette".into(),
            keys: "Ctrl+Shift+P, F1".into(),
        },
        Note {
            app: "VS Code".into(),
            title: "Keyboard shortcuts".into(),
            keys: "Ctrl+K Ctrl+S".into(),
        },
    ]
}

fn app() -> App {
    let config = Config {
        notes: notes(),
        ..Config::default()
    };
    let mut app = App::with_config(cosmic::app::Core::default(), config);
    app.set_shortcuts(Loaded {
        defaults: ron::from_str(DEFAULTS).expect("the defaults"),
        custom: ron::from_str(CUSTOM).expect("the custom bindings"),
        system_actions: ron::from_str(SYSTEM).expect("the system actions"),
    });
    app
}

fn binding(text: &str) -> Binding {
    Binding::from_str(text).expect("a binding")
}

fn draft(target: Target) -> Draft {
    Draft {
        target,
        typed: String::new(),
        conflict: None,
        problem: None,
    }
}

fn main_page() -> App {
    let mut app = app();
    app.highlight = Some(1);
    app
}

fn search() -> App {
    let mut app = app();
    app.query = "term".into();
    app
}

fn keys_search() -> App {
    let mut app = app();
    app.query = "Super+Shift".into();
    app
}

fn free() -> App {
    let mut app = app();
    app.query = "Super+Ctrl+K".into();
    app
}

fn recording() -> App {
    let mut app = app();
    app.unfolded = Some(Source::Shortcut(Action::Maximize));
    let mut draft = draft(Target::Binding {
        action: Action::Maximize,
        old: None,
    });
    draft.typed = "Super+Sh".into();
    app.draft = Some(draft);
    app
}

fn unfolded() -> App {
    let mut app = app();
    app.unfolded = Some(Source::Shortcut(Action::Maximize));
    app
}

fn conflict() -> App {
    let mut app = app();
    let terminal = Action::System(System::Terminal);
    app.query = "terminal".into();
    app.unfolded = Some(Source::Shortcut(terminal.clone()));
    let mut draft = draft(Target::Binding {
        action: terminal,
        old: Some(binding("Super+t")),
    });
    draft.conflict = Some(Conflict {
        binding: binding("Super+q"),
        name: "Close the window".into(),
    });
    app.draft = Some(draft);
    app
}

fn settings() -> App {
    let mut app = app();
    app.page = Page::Settings;
    app.config.hidden_categories = vec!["accessibility".into()];
    app
}

fn notes_page() -> App {
    let mut app = app();
    app.page = Page::Notes;
    app.note_draft = Some((1, notes()[1].clone()));
    app
}

fn new_shortcut() -> App {
    let mut app = app();
    app.page = Page::NewShortcut;
    app.new_command = NewCommand {
        name: "Notes".into(),
        command: "gnome-text-editor ~/notes.md".into(),
        keys: Some(binding("Super+n")),
    };
    app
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
fn framed(content: cosmic::Element<'_, Message>, width: Length) -> cosmic::Element<'_, Message> {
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "snapshots".to_owned());
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;

    let pictures = vec![
        ("main", main_page()),
        ("search", search()),
        ("keys", keys_search()),
        ("free", free()),
        ("recording", recording()),
        ("unfolded", unfolded()),
        ("conflict", conflict()),
        ("settings", settings()),
        ("notes", notes_page()),
        ("new", new_shortcut()),
    ];
    let core = cosmic::app::Core::default();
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
            &draw(
                framed(view::panel::button(&core.applet).into(), Length::Shrink),
                &theme,
                Size::new(POPUP_WIDTH, MAX_HEIGHT),
            ),
        )?;
        save(
            &folder.join(format!("overlay-{shade}.png")),
            &draw(
                view::overlay(&pictures[0].1),
                &theme,
                Size::new(900.0, 900.0),
            ),
        )?;
    }
    println!("saved to {}", folder.display());
    Ok(())
}
