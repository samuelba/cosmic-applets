//! A COSMIC panel applet for Tailscale and NetBird.

mod app;
mod backends;
mod config;
mod icons;
mod view;

fn main() -> cosmic::iced::Result {
    // The installer reads the version this way, without starting the applet.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("cosmic-vpn-applet {}", cosmic_vpn_update::CURRENT_VERSION);
        return Ok(());
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,cosmic_vpn=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    cosmic::applet::run::<app::App>(())
}
