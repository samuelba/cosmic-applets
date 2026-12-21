//! A COSMIC panel applet with a menu of your own commands.

use cosmic_command_applet::app;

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
                .unwrap_or_else(|_| "warn,cosmic_command=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    cosmic::applet::run::<app::App>(())
}
