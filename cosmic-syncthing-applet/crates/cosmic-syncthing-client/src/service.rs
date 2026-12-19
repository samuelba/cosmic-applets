//! The user's `syncthing.service`, through systemd on the session bus.

use cosmic_syncthing_core::Error;
use zbus::proxy::CacheProperties;
use zbus::{Connection, OwnedObjectPath, Proxy};

pub const UNIT: &str = "syncthing.service";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const MANAGER_PATH: &str = "/org/freedesktop/systemd1";
const MANAGER: &str = "org.freedesktop.systemd1.Manager";
const UNIT_INTERFACE: &str = "org.freedesktop.systemd1.Unit";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitState {
    /// No such unit, or systemd cannot be asked: there is nothing to start or stop.
    Missing,
    Active,
    Inactive,
    Failed,
    /// Starting, stopping or reloading.
    Changing,
}

impl UnitState {
    fn parse(load: &str, active: &str) -> Self {
        if load != "loaded" {
            return Self::Missing;
        }
        match active {
            "active" => Self::Active,
            "inactive" => Self::Inactive,
            "failed" => Self::Failed,
            _ => Self::Changing,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Start,
    Stop,
    Restart,
}

impl Command {
    fn method(self) -> &'static str {
        match self {
            Self::Start => "StartUnit",
            Self::Stop => "StopUnit",
            Self::Restart => "RestartUnit",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Service {
    bus: Option<Connection>,
}

impl Service {
    pub async fn session() -> Self {
        Self {
            bus: Connection::session().await.ok(),
        }
    }

    pub fn new(bus: Option<Connection>) -> Self {
        Self { bus }
    }

    pub async fn state(&self) -> UnitState {
        let Some(bus) = &self.bus else {
            return UnitState::Missing;
        };
        let state: zbus::Result<UnitState> = async {
            let path: OwnedObjectPath = proxy(bus, MANAGER_PATH, MANAGER)
                .await?
                .call("LoadUnit", &(UNIT,))
                .await?;
            let unit = proxy(bus, path.as_str(), UNIT_INTERFACE).await?;
            let load: String = unit.get_property("LoadState").await?;
            let active: String = unit.get_property("ActiveState").await?;
            Ok(UnitState::parse(&load, &active))
        }
        .await;
        state.unwrap_or_else(|error| {
            tracing::debug!(%error, "cannot ask systemd about Syncthing");
            UnitState::Missing
        })
    }

    pub async fn run(&self, command: Command) -> Result<(), Error> {
        let bus = self
            .bus
            .as_ref()
            .ok_or_else(|| Error::Service("There is no session bus.".to_owned()))?;
        let job: zbus::Result<OwnedObjectPath> = async {
            proxy(bus, MANAGER_PATH, MANAGER)
                .await?
                .call(command.method(), &(UNIT, "replace"))
                .await
        }
        .await;
        job.map(|_| ())
            .map_err(|error| Error::Service(format!("systemd refused: {error}")))
    }
}

async fn proxy<'a>(bus: &Connection, path: &'a str, interface: &'a str) -> zbus::Result<Proxy<'a>> {
    zbus::proxy::Builder::new(bus)
        .destination(SYSTEMD)
        .path(path)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_loaded_unit_has_a_state() {
        assert_eq!(
            UnitState::parse("not-found", "inactive"),
            UnitState::Missing
        );
        assert_eq!(UnitState::parse("masked", "active"), UnitState::Missing);
        assert_eq!(UnitState::parse("loaded", "active"), UnitState::Active);
        assert_eq!(UnitState::parse("loaded", "inactive"), UnitState::Inactive);
        assert_eq!(UnitState::parse("loaded", "failed"), UnitState::Failed);
        assert_eq!(
            UnitState::parse("loaded", "activating"),
            UnitState::Changing
        );
    }
}
