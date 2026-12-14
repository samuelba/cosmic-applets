//! What the applet shows and does, independent of the VPN behind it. Each backend turns its
//! daemon's state into a [`Status`] and carries out [`Command`]s.

mod error;

pub use error::{Error, Fix};

use std::fmt;
use std::future::Future;

use futures::stream::BoxStream;

/// The VPNs the applet knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VpnKind {
    Tailscale,
    NetBird,
}

impl VpnKind {
    pub const ALL: [VpnKind; 2] = [VpnKind::Tailscale, VpnKind::NetBird];

    pub fn name(self) -> &'static str {
        match self {
            VpnKind::Tailscale => "Tailscale",
            VpnKind::NetBird => "NetBird",
        }
    }
}

impl fmt::Display for VpnKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Where the connection stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Connection {
    /// Not connected, by choice.
    #[default]
    Disconnected,
    Connecting,
    Connected,
    /// The daemon needs the user to sign in. `url`, when known, is where.
    NeedsLogin {
        url: Option<String>,
    },
    /// Signed in, but an admin has to approve this device first.
    NeedsApproval,
}

impl Connection {
    /// Whether the connection toggle shows as on: connected, or on the way there.
    pub fn is_on(&self) -> bool {
        matches!(self, Connection::Connected | Connection::Connecting)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Connection::Disconnected => "Disconnected",
            Connection::Connecting => "Connecting…",
            Connection::Connected => "Connected",
            Connection::NeedsLogin { .. } => "Signed out",
            Connection::NeedsApproval => "Waiting for approval",
        }
    }
}

/// This machine, as the VPN sees it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Device {
    pub name: String,
    /// The full DNS name, without the trailing dot.
    pub dns_name: Option<String>,
    pub ips: Vec<String>,
}

/// Another machine on the network.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Peer {
    /// The backend's stable ID for the peer.
    pub id: String,
    /// The short name.
    pub name: String,
    pub dns_name: Option<String>,
    pub ips: Vec<String>,
    pub os: Option<String>,
    pub online: bool,
    /// How traffic reaches it, e.g. "Direct", "Relayed (fra)" or "P2P, 12 ms".
    pub detail: Option<String>,
    /// Whether traffic leaves through this peer.
    pub is_exit_node: bool,
}

/// A peer that can carry all traffic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitNode {
    /// What [`Command::SetExitNode`] takes.
    pub id: String,
    pub name: String,
    pub online: bool,
    pub selected: bool,
}

/// A routed network the user can turn on or off (NetBird networks and Tailscale subnets alike).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Network {
    pub id: String,
    /// The address range, e.g. `10.0.0.0/24`, or the domains for a DNS route.
    pub range: String,
    pub selected: bool,
}

/// An account (Tailscale) or profile (NetBird).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// What [`Command::SwitchProfile`] takes.
    pub id: String,
    pub name: String,
    /// The network it belongs to, when the backend knows it.
    pub detail: Option<String>,
    pub active: bool,
}

/// The on/off settings the applet offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToggleKey {
    /// Use the subnet routes other peers advertise.
    AcceptRoutes,
    /// Use the network's DNS settings.
    AcceptDns,
    /// Let peers reach this machine over SSH through the VPN.
    Ssh,
    /// Refuse every incoming connection.
    BlockIncoming,
    /// While using an exit node, keep reaching the local network directly.
    ExitNodeAllowLan,
    /// Keep traffic from reaching the local network through the VPN (NetBird).
    BlockLan,
    /// Connect to peers only when traffic needs them (NetBird).
    LazyConnections,
}

impl ToggleKey {
    pub fn label(self) -> &'static str {
        match self {
            ToggleKey::AcceptRoutes => "Use subnet routes",
            ToggleKey::AcceptDns => "Use network DNS",
            ToggleKey::Ssh => "Allow SSH to this device",
            ToggleKey::BlockIncoming => "Block incoming connections",
            ToggleKey::ExitNodeAllowLan => "Allow local network access",
            ToggleKey::BlockLan => "Block local network access",
            ToggleKey::LazyConnections => "Connect to peers on demand",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Toggle {
    pub key: ToggleKey,
    pub on: bool,
}

/// Everything the applet shows for one VPN.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub kind: VpnKind,
    pub connection: Connection,
    /// The daemon's version.
    pub version: Option<String>,
    /// The tailnet, or the NetBird management server.
    pub network_name: Option<String>,
    pub device: Option<Device>,
    /// Sorted: online first, then by name.
    pub peers: Vec<Peer>,
    pub exit_nodes: Vec<ExitNode>,
    pub networks: Vec<Network>,
    pub profiles: Vec<Profile>,
    pub toggles: Vec<Toggle>,
    /// Problems the daemon reports, worded for people.
    pub warnings: Vec<String>,
    /// Set when the daemon answers but refuses what the applet needs; the rest of the status
    /// may then be partial.
    pub limited: Option<Error>,
}

impl Status {
    pub fn new(kind: VpnKind) -> Self {
        Self {
            kind,
            connection: Connection::Disconnected,
            version: None,
            network_name: None,
            device: None,
            peers: Vec::new(),
            exit_nodes: Vec::new(),
            networks: Vec::new(),
            profiles: Vec::new(),
            toggles: Vec::new(),
            warnings: Vec::new(),
            limited: None,
        }
    }

    pub fn toggle(&self, key: ToggleKey) -> Option<bool> {
        self.toggles.iter().find(|t| t.key == key).map(|t| t.on)
    }

    pub fn selected_exit_node(&self) -> Option<&ExitNode> {
        self.exit_nodes.iter().find(|node| node.selected)
    }

    pub fn online_peers(&self) -> usize {
        self.peers.iter().filter(|peer| peer.online).count()
    }
}

/// Sorts peers online first, then by name, ignoring case.
pub fn sort_peers(peers: &mut [Peer]) {
    peers.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// What the user asks a backend to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Connect,
    Disconnect,
    /// Start signing in; the backend answers with [`Outcome::OpenUrl`] when the user has to
    /// visit a page.
    Login,
    /// `None` stops using an exit node.
    SetExitNode(Option<String>),
    SetNetwork {
        id: String,
        selected: bool,
    },
    SwitchProfile(String),
    SetToggle(ToggleKey, bool),
}

/// What came of a [`Command`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// The user has to open this page, e.g. to sign in.
    OpenUrl(String),
}

/// Something the daemon said on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The state changed; ask for [`Backend::status`] again.
    Changed,
    /// The daemon wants the user to open this page, e.g. to sign in.
    OpenUrl(String),
    /// Files came in (Taildrop).
    FilesWaiting,
}

/// A VPN daemon the applet talks to.
pub trait Backend: Send + Sync + 'static {
    fn kind(&self) -> VpnKind;

    /// Whether the VPN is installed here at all.
    fn installed(&self) -> bool;

    fn status(&self) -> impl Future<Output = Result<Status, Error>> + Send;

    fn run(&self, command: Command) -> impl Future<Output = Result<Outcome, Error>> + Send;

    /// Changes as the daemon pushes them. The stream ends when the connection to the daemon
    /// drops; the caller then waits and asks again.
    fn watch(&self) -> impl Future<Output = Result<BoxStream<'static, Event>, Error>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(name: &str, online: bool) -> Peer {
        Peer {
            id: name.to_owned(),
            name: name.to_owned(),
            online,
            ..Peer::default()
        }
    }

    #[test]
    fn peers_sort_online_first_then_by_name() {
        let mut peers = vec![
            peer("zeta", true),
            peer("Alpha", false),
            peer("beta", true),
            peer("alpha2", false),
        ];
        sort_peers(&mut peers);
        let names: Vec<_> = peers.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["beta", "zeta", "Alpha", "alpha2"]);
    }

    #[test]
    fn status_helpers() {
        let mut status = Status::new(VpnKind::Tailscale);
        status.peers = vec![peer("a", true), peer("b", false)];
        status.toggles = vec![Toggle {
            key: ToggleKey::Ssh,
            on: true,
        }];
        status.exit_nodes = vec![
            ExitNode {
                id: "1".into(),
                name: "one".into(),
                online: true,
                selected: false,
            },
            ExitNode {
                id: "2".into(),
                name: "two".into(),
                online: true,
                selected: true,
            },
        ];
        assert_eq!(status.online_peers(), 1);
        assert_eq!(status.toggle(ToggleKey::Ssh), Some(true));
        assert_eq!(status.toggle(ToggleKey::AcceptDns), None);
        assert_eq!(
            status.selected_exit_node().map(|n| n.id.as_str()),
            Some("2")
        );
    }

    #[test]
    fn connection_labels_and_state() {
        assert!(Connection::Connected.is_on());
        assert!(Connection::Connecting.is_on());
        assert!(!Connection::NeedsLogin { url: None }.is_on());
        assert!(!Connection::Disconnected.is_on());
        assert_eq!(Connection::NeedsApproval.label(), "Waiting for approval");
        assert_eq!(VpnKind::NetBird.to_string(), "NetBird");
        for key in [
            ToggleKey::AcceptRoutes,
            ToggleKey::AcceptDns,
            ToggleKey::Ssh,
            ToggleKey::BlockIncoming,
            ToggleKey::ExitNodeAllowLan,
            ToggleKey::BlockLan,
            ToggleKey::LazyConnections,
        ] {
            assert!(!key.label().is_empty());
        }
    }
}
