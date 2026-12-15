//! Runs status reads and commands on whichever VPN they are for, and follows each daemon's
//! pushed changes. Backends are made where they are used, inside the async runtime: NetBird's
//! gRPC channel needs one.

use std::time::Duration;

use cosmic_vpn_core::{Backend as _, Command, Error, Event, Outcome, Status, VpnKind};
use cosmic_vpn_netbird::NetBird;
use cosmic_vpn_tailscale::Tailscale;
use futures::{SinkExt as _, Stream, StreamExt as _};

pub fn installed(kind: VpnKind) -> bool {
    match kind {
        VpnKind::Tailscale => cosmic_vpn_tailscale::installed(),
        VpnKind::NetBird => cosmic_vpn_netbird::installed(),
    }
}

pub async fn status(kind: VpnKind) -> Result<Status, Error> {
    match kind {
        VpnKind::Tailscale => Tailscale::default().status().await,
        VpnKind::NetBird => NetBird::default().status().await,
    }
}

pub async fn run(kind: VpnKind, command: Command) -> Result<Outcome, Error> {
    match kind {
        VpnKind::Tailscale => Tailscale::default().run(command).await,
        VpnKind::NetBird => NetBird::default().run(command).await,
    }
}

async fn events(kind: VpnKind) -> Result<futures::stream::BoxStream<'static, Event>, Error> {
    match kind {
        VpnKind::Tailscale => Tailscale::default().watch().await,
        VpnKind::NetBird => NetBird::default().watch().await,
    }
}

/// The daemon's changes, for as long as the applet runs. When the daemon goes away the stream
/// says so with [`Event::Changed`] and tries again, waiting longer each time, up to half a
/// minute.
// `Subscription::run_with` hands its data over by reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
pub fn watch(kind: &VpnKind) -> impl Stream<Item = (VpnKind, Event)> + use<> {
    let kind = *kind;
    cosmic::iced::stream::channel(16, async move |mut output| {
        let mut wait = Duration::from_secs(1);
        loop {
            match events(kind).await {
                Ok(mut events) => {
                    wait = Duration::from_secs(1);
                    while let Some(event) = events.next().await {
                        if output.send((kind, event)).await.is_err() {
                            return;
                        }
                    }
                }
                Err(error) => tracing::debug!(%kind, %error, "cannot watch the daemon"),
            }
            if output.send((kind, Event::Changed)).await.is_err() {
                return;
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(Duration::from_secs(30));
        }
    })
}
