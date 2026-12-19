//! What the applet asks of the desktop: web pages, files and notifications.

use std::path::Path;

use crate::app::APP_ID;

/// Opens a web page; anything else is refused.
pub(crate) fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        tracing::warn!(url, "not opening a page that is not on the web");
        return;
    }
    if let Err(error) = open::that_detached(url) {
        tracing::warn!(%error, url, "cannot open the page");
    }
}

/// Opens a file or folder of this computer with its usual application.
pub(crate) fn open_path(path: &str) {
    let path = Path::new(path);
    if !path.is_absolute() || !path.exists() {
        tracing::info!(path = %path.display(), "not opening what is not there");
        return;
    }
    if let Err(error) = open::that_detached(path) {
        tracing::warn!(%error, path = %path.display(), "cannot open it");
    }
}

/// Shows a desktop notification without holding up the applet.
pub(crate) fn notify(summary: &str, body: &str) {
    let summary = summary.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        if let Err(error) = notify_rust::Notification::new()
            .appname("Syncthing")
            .icon(APP_ID)
            .summary(&summary)
            .body(&body)
            .show()
        {
            tracing::debug!(%error, "cannot show a notification");
        }
    });
}
