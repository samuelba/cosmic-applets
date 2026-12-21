//! What the applet asks of the desktop: notifications and the project's page.

use crate::app::APP_ID;

/// Opens a page in the browser, without holding up the applet.
pub(crate) fn open_url(url: &str) {
    if let Err(error) = open::that_detached(url) {
        tracing::warn!(%error, url, "cannot open the page");
    }
}

/// Shows a desktop notification without holding up the applet.
pub(crate) fn notify(summary: &str, body: &str) {
    let summary = summary.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        if let Err(error) = notify_rust::Notification::new()
            .appname("Cheat sheet")
            .icon(APP_ID)
            .summary(&summary)
            .body(&body)
            .show()
        {
            tracing::debug!(%error, "cannot show a notification");
        }
    });
}
