//! A container as the applet sees it, and the events that change it.

use std::collections::BTreeMap;

use jiff::Timestamp;

use crate::Engine;
use crate::wire;

/// The label distrobox puts on its containers.
const DISTROBOX: (&str, &str) = ("manager", "distrobox");
const TOOLBOX: &str = "com.github.containers.toolbox";
const COMPOSE_PROJECT: &str = "com.docker.compose.project";
const COMPOSE_SERVICE: &str = "com.docker.compose.service";
/// The services this one waits for, as `service:condition:restart` separated by commas.
const COMPOSE_DEPENDS_ON: &str = "com.docker.compose.depends_on";
/// Ports that usually speak HTTPS, so their links open as `https://`.
const TLS_PORTS: [u16; 3] = [443, 8443, 9443];
/// Ports of databases, mail, brokers and shells, which no browser opens: their address is only
/// copied.
const NOT_WEB: [u16; 22] = [
    21, 22, 25, 53, 465, 587, 1025, 1433, 1521, 2181, 3306, 4222, 5432, 5672, 6379, 9042, 9092,
    11211, 27017, 33060, 50000, 61616,
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Distrobox,
    Toolbox,
    Compose {
        project: String,
        service: String,
        /// The services it waits for.
        depends_on: Vec<String>,
    },
    Plain,
}

impl Kind {
    fn from_labels(labels: &BTreeMap<String, String>) -> Self {
        let label = |key: &str| labels.get(key).map(String::as_str);
        if label(DISTROBOX.0) == Some(DISTROBOX.1) {
            Self::Distrobox
        } else if label(TOOLBOX) == Some("true") {
            Self::Toolbox
        } else if let Some(project) = label(COMPOSE_PROJECT).filter(|p| !p.is_empty()) {
            Self::Compose {
                project: project.to_owned(),
                service: label(COMPOSE_SERVICE).unwrap_or_default().to_owned(),
                depends_on: label(COMPOSE_DEPENDS_ON)
                    .unwrap_or_default()
                    .split(',')
                    .filter_map(|dependency| dependency.split(':').next())
                    .map(str::trim)
                    .filter(|service| !service.is_empty())
                    .map(str::to_owned)
                    .collect(),
            }
        } else {
            Self::Plain
        }
    }

    /// A distrobox or a toolbox: a box one works in, entered with its own tool.
    pub fn is_box(&self) -> bool {
        matches!(self, Self::Distrobox | Self::Toolbox)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Created,
    Running,
    Paused,
    Restarting,
    Stopping,
    Exited,
    Dead,
}

impl State {
    pub fn parse(text: &str) -> Self {
        match text {
            "running" => Self::Running,
            "paused" => Self::Paused,
            "restarting" => Self::Restarting,
            "removing" | "stopping" => Self::Stopping,
            "dead" => Self::Dead,
            "created" | "configured" | "initialized" => Self::Created,
            _ => Self::Exited,
        }
    }

    /// Whether it uses the computer: it can be stopped, entered and measured.
    pub fn is_up(self) -> bool {
        matches!(self, Self::Running | Self::Paused | Self::Restarting)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Health {
    /// It has no health check.
    #[default]
    None,
    Starting,
    Healthy,
    Unhealthy,
}

impl Health {
    pub fn parse(text: &str) -> Self {
        match text {
            "starting" => Self::Starting,
            "healthy" => Self::Healthy,
            "unhealthy" => Self::Unhealthy,
            _ => Self::None,
        }
    }
}

/// How the container last ended.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Exit {
    pub code: i64,
    pub oom: bool,
    /// What the engine says went wrong, e.g. when the command could not start.
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    pub private: u16,
    pub protocol: String,
    /// The port on this computer, for a published port.
    pub public: Option<u16>,
    /// The address it is published on, when it is not every address.
    pub host: Option<String>,
}

/// The container's address on one of its networks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub network: String,
    pub ip: String,
}

/// Where this computer reaches one of the container's TCP ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// `host:port`, to copy.
    pub address: String,
    /// The page it may serve, unless the port is one that no browser opens.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub engine: Engine,
    pub id: String,
    pub name: String,
    pub image: String,
    pub kind: Kind,
    pub state: State,
    pub health: Health,
    pub exit: Exit,
    pub ports: Vec<Port>,
    pub addresses: Vec<Address>,
    pub created: Option<Timestamp>,
    pub started: Option<Timestamp>,
    pub finished: Option<Timestamp>,
}

/// A time the engine sent, or none for its "never" of year 1.
fn time(text: &str) -> Option<Timestamp> {
    text.parse::<Timestamp>()
        .ok()
        .filter(|time| time.as_second() > 0)
}

impl Container {
    pub fn from_inspect(engine: Engine, inspect: wire::Inspect) -> Self {
        let labels = inspect.config.labels.unwrap_or_default();
        let state = &inspect.state;
        Self {
            engine,
            name: inspect.name.trim_start_matches('/').to_owned(),
            image: inspect.config.image,
            kind: Kind::from_labels(&labels),
            state: State::parse(&state.status),
            // The engine keeps the last health of a container that stopped.
            health: state
                .health
                .as_ref()
                .filter(|_| State::parse(&state.status).is_up())
                .map_or(Health::None, |health| Health::parse(&health.status)),
            exit: Exit {
                code: state.exit_code,
                oom: state.oom_killed,
                error: state.error.clone(),
            },
            ports: ports(inspect.network_settings.ports.unwrap_or_default()),
            addresses: addresses(inspect.network_settings.networks.unwrap_or_default()),
            created: time(&inspect.created),
            started: time(&state.started_at),
            finished: time(&state.finished_at),
            id: inspect.id,
        }
    }

    pub fn is_up(&self) -> bool {
        self.state.is_up()
    }

    /// The compose project it belongs to.
    pub fn project(&self) -> Option<&str> {
        match &self.kind {
            Kind::Compose { project, .. } => Some(project),
            _ => None,
        }
    }

    /// Its compose service, and the services it waits for.
    pub fn service(&self) -> Option<(&str, &[String])> {
        match &self.kind {
            Kind::Compose {
                service,
                depends_on,
                ..
            } => Some((service, depends_on)),
            _ => None,
        }
    }

    pub fn is_unhealthy(&self) -> bool {
        self.is_up() && self.health == Health::Unhealthy
    }

    /// Its TCP ports as this computer reaches them: published ports on this computer, else the
    /// container's own address on a bridge network.
    pub fn endpoints(&self) -> Vec<Endpoint> {
        if self.state != State::Running {
            return Vec::new();
        }
        let address = self
            .addresses
            .iter()
            .find(|address| !address.ip.contains(':'))
            .map(|address| address.ip.as_str());
        let mut endpoints: Vec<Endpoint> = Vec::new();
        for port in self.ports.iter().filter(|port| port.protocol == "tcp") {
            let scheme = if TLS_PORTS.contains(&port.private) {
                "https"
            } else {
                "http"
            };
            let (host, number) = match (port.public, address) {
                (Some(public), _) => (port.host.as_deref().unwrap_or("localhost"), public),
                (None, Some(address)) => (address, port.private),
                (None, None) => continue,
            };
            let address = if host.contains(':') {
                format!("[{host}]:{number}")
            } else {
                format!("{host}:{number}")
            };
            if endpoints.iter().any(|endpoint| endpoint.address == address) {
                continue;
            }
            endpoints.push(Endpoint {
                url: (!NOT_WEB.contains(&port.private)).then(|| format!("{scheme}://{address}/")),
                address,
            });
        }
        endpoints
    }
}

fn ports(published: BTreeMap<String, Option<Vec<wire::Binding>>>) -> Vec<Port> {
    let mut ports = Vec::new();
    for (key, bindings) in published {
        let (number, protocol) = key.split_once('/').unwrap_or((&key, "tcp"));
        let Ok(private) = number.parse::<u16>() else {
            continue;
        };
        let bindings = bindings.unwrap_or_default();
        if bindings.is_empty() {
            ports.push(Port {
                private,
                protocol: protocol.to_owned(),
                public: None,
                host: None,
            });
        }
        for binding in bindings {
            let host = match binding.host_ip.as_str() {
                "" | "0.0.0.0" | "::" => None,
                "127.0.0.1" | "::1" => Some("localhost".to_owned()),
                other => Some(other.to_owned()),
            };
            ports.push(Port {
                private,
                protocol: protocol.to_owned(),
                public: binding.host_port.parse().ok(),
                host,
            });
        }
    }
    ports.sort();
    // Docker publishes each port on IPv4 and IPv6 alike.
    ports.dedup();
    ports
}

fn addresses(networks: BTreeMap<String, wire::Network>) -> Vec<Address> {
    let mut addresses = Vec::new();
    for (network, settings) in networks {
        for ip in [settings.ip_address, settings.global_ipv6_address] {
            if !ip.is_empty() {
                addresses.push(Address {
                    network: network.clone(),
                    ip,
                });
            }
        }
    }
    addresses
}

/// What happened to a container, from the engine's events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Create,
    Start,
    /// It ended, with this exit code when the engine tells it.
    Die {
        code: Option<i64>,
    },
    /// Someone sent it a signal, e.g. to stop it.
    Kill,
    Stop,
    Destroy,
    Oom,
    Health(Health),
    Pause,
    Unpause,
    Rename,
    /// Exec sessions, attaching and the like, which change nothing the applet shows.
    Other,
}

impl Action {
    /// Whether the container should be read again after it.
    pub fn changes_container(&self) -> bool {
        !matches!(self, Self::Other | Self::Oom | Self::Kill | Self::Destroy)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub name: String,
    pub action: Action,
    /// In seconds since 1970.
    pub time: i64,
}

impl Event {
    /// A container's event, or none for images, networks, volumes and the like.
    pub fn from_wire(event: &wire::Event) -> Option<Self> {
        if event.kind != "container" || event.actor.id.is_empty() {
            return None;
        }
        let actor = &event.actor;
        let action = match event.action.as_str() {
            "create" => Action::Create,
            "start" => Action::Start,
            "die" | "died" => Action::Die {
                code: actor
                    .attribute("exitCode")
                    .or_else(|| actor.attribute("containerExitCode"))
                    .and_then(|code| code.parse().ok()),
            },
            "kill" => Action::Kill,
            "stop" => Action::Stop,
            "destroy" | "remove" | "cleanup" => Action::Destroy,
            "oom" => Action::Oom,
            "pause" => Action::Pause,
            "unpause" => Action::Unpause,
            "rename" => Action::Rename,
            // Docker: `health_status: unhealthy`. Podman: `health_status`, with an attribute.
            action if action.starts_with("health_status") => {
                let status = action
                    .split_once(':')
                    .map(|(_, status)| status.trim().to_owned())
                    .or_else(|| actor.attribute("health_status"))
                    .unwrap_or_default();
                Action::Health(Health::parse(&status))
            }
            _ => Action::Other,
        };
        Some(Self {
            id: actor.id.clone(),
            name: actor.attribute("name").unwrap_or_default(),
            action,
            time: event.time,
        })
    }
}
