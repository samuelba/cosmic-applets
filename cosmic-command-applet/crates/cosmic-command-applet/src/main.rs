//! A COSMIC panel applet with a menu of your own commands. `--edit [file]` opens the window that
//! edits the menu, and `--open` opens the menu in the panel, for a keyboard shortcut.

use cosmic_command_applet::{app, editor, ipc};

fn main() -> cosmic::iced::Result {
    let mut args = std::env::args().skip(1);
    let first = args.next();
    // The installer reads the version this way, without starting the applet.
    if first.as_deref() == Some("--version") {
        println!("{} {}", app::APPLET.name, app::APPLET.version);
        return Ok(());
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,cosmic_command=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    if first.as_deref() == Some("--open") {
        if !ipc::open() {
            std::process::exit(1);
        }
        return Ok(());
    }
    if first.as_deref() == Some("--edit") {
        return editor::run(args.next().map(std::path::PathBuf::from));
    }
    cosmic::applet::run::<app::App>(())
}
