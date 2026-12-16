//! What the applet asks of the desktop: web pages, the settings and notifications.

use crate::app::APP_ID;

/// Opens a web page; anything else a network might name is refused.
pub(crate) fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        tracing::warn!(url, "not opening a page that is not on the web");
        return;
    }
    if let Err(error) = open::that_detached(url) {
        tracing::warn!(%error, url, "cannot open the page");
    }
}

/// Opens COSMIC Settings. With a token from the compositor its window comes to the front.
pub(crate) fn open_settings(page: &str, token: Option<&str>) {
    let mut settings = std::process::Command::new("cosmic-settings");
    settings.arg(page);
    if let Some(token) = token {
        settings
            .env("XDG_ACTIVATION_TOKEN", token)
            .env("DESKTOP_STARTUP_ID", token);
    }
    match settings.spawn() {
        // Waiting for it leaves no zombie behind.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => tracing::warn!(%error, "cannot open the settings"),
    }
}

/// Shows a desktop notification without holding up the applet.
pub(crate) fn notify(summary: &str, body: &str) {
    let summary = summary.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        if let Err(error) = notify_rust::Notification::new()
            .appname("Network")
            .icon(APP_ID)
            .summary(&summary)
            .body(&body)
            .show()
        {
            tracing::debug!(%error, "cannot show a notification");
        }
    });
}
