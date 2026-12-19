//! What the applet asks of the desktop: pages in the browser, and notifications.

use std::net::IpAddr;

use crate::app::APP_ID;

/// Opens a page that a container serves, or the project's page; anything else is refused, as the
/// addresses come from what the engine says.
pub(crate) fn open_url(url: &str) {
    if !is_openable(url) {
        tracing::warn!(
            url,
            "not opening a page that is not a container's or the project's"
        );
        return;
    }
    if let Err(error) = open::that_detached(url) {
        tracing::warn!(%error, url, "cannot open the page");
    }
}

/// `https://github.com/…`, or `http(s)://` to this computer or a container's private address.
pub(crate) fn is_openable(url: &str) -> bool {
    if url.starts_with("https://github.com/") {
        return true;
    }
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains(['@', '\\']) {
        return false;
    }
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    if host == "localhost" {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local(),
        Err(_) => false,
    }
}

/// Shows a desktop notification without holding up the applet.
pub(crate) fn notify(summary: &str, body: &str) {
    let summary = summary.to_owned();
    let body = body.to_owned();
    std::thread::spawn(move || {
        if let Err(error) = notify_rust::Notification::new()
            .appname("Containers")
            .icon(APP_ID)
            .summary(&summary)
            .body(&body)
            .show()
        {
            tracing::debug!(%error, "cannot show a notification");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_containers_and_the_project_open() {
        assert!(is_openable("http://localhost:8080/"));
        assert!(is_openable("https://127.0.0.1:8443/"));
        assert!(is_openable("http://172.21.0.2:80/"));
        assert!(is_openable("http://10.88.0.4:3000/"));
        assert!(is_openable("http://[fd00::2]:80/"));
        assert!(is_openable("http://[::1]:80/"));
        assert!(is_openable("https://github.com/samuelba/cosmic-applets"));
        assert!(!is_openable("http://8.8.8.8/"));
        assert!(!is_openable("https://example.org/"));
        assert!(!is_openable("file:///etc/passwd"));
        assert!(!is_openable("http://[2001:db8::1]/"));
        assert!(!is_openable("javascript:alert(1)"));
        assert!(!is_openable("http://localhost:80@example.org/"));
        assert!(!is_openable("http://localhost\\@example.org/"));
    }
}
