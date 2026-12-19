//! A COSMIC panel applet for distroboxes, compose stacks and containers.

use cosmic_container_applet::app;

fn main() -> cosmic::iced::Result {
    // The installer reads the version this way, without starting the applet.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("{} {}", app::APPLET.name, app::APPLET.version);
        return Ok(());
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,cosmic_container=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    cosmic::applet::run::<app::App>(())
}
