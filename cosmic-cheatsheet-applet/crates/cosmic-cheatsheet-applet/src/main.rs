//! A COSMIC panel applet with a cheat sheet of the keyboard shortcuts. `--open` opens the sheet in
//! the panel, for a keyboard shortcut.

use cosmic_cheatsheet_applet::{app, ipc};

fn main() -> cosmic::iced::Result {
    let first = std::env::args().nth(1);
    // The installer reads the version this way, without starting the applet.
    if first.as_deref() == Some("--version") {
        println!("{} {}", app::APPLET.name, app::APPLET.version);
        return Ok(());
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,cosmic_cheatsheet=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    if first.as_deref() == Some("--open") {
        if !ipc::open() {
            std::process::exit(1);
        }
        return Ok(());
    }
    cosmic::applet::run::<app::App>(())
}
