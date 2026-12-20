//! Podman's socket, which systemd starts for this user on request.

use cosmic_container_core::Error;
use zbus::proxy::CacheProperties;
use zbus::{Connection, OwnedObjectPath};

pub const PODMAN_SOCKET: &str = "podman.socket";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const MANAGER_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";

/// Starts this user's `podman.socket` on the session bus, or on `bus` when given.
pub async fn start_podman_socket(bus: Option<Connection>) -> Result<(), Error> {
    let bus = match bus {
        Some(bus) => bus,
        None => Connection::session()
            .await
            .map_err(|error| Error::Service(format!("There is no session bus: {error}")))?,
    };
    let job: zbus::Result<OwnedObjectPath> = async {
        let systemd: zbus::Proxy<'_> = zbus::proxy::Builder::new(&bus)
            .destination(SYSTEMD)
            .path(MANAGER_PATH)
            .interface(MANAGER)
            .cache_properties(CacheProperties::No)
            .build()
            .await?;
        systemd.call("StartUnit", &(PODMAN_SOCKET, "replace")).await
    }
    .await;
    job.map(drop)
        .map_err(|error| Error::Service(format!("systemd cannot start {PODMAN_SOCKET}: {error}")))
}
