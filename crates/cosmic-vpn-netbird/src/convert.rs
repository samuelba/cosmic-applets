//! Turns the daemon's answers into the applet's model.

use cosmic_vpn_core::{
    Connection, Device, Error, ExitNode, Network, Peer, Profile, Status, Toggle, ToggleKey,
    VpnKind, sort_peers,
};

use crate::proto;

pub fn connection(status: &str) -> Connection {
    match status {
        "Connected" => Connection::Connected,
        "Connecting" => Connection::Connecting,
        "NeedsLogin" | "LoginFailed" | "SessionExpired" => Connection::NeedsLogin { url: None },
        // Idle, and anything newer daemons add.
        _ => Connection::Disconnected,
    }
}

/// Whether a range is a default route, which makes its network an exit node. The daemon may
/// join a v4 and a v6 range with a comma.
pub fn is_default_route(range: &str) -> bool {
    range
        .split(',')
        .map(str::trim)
        .any(|part| matches!(part, "0.0.0.0/0" | "::/0"))
}

/// `100.92.0.1/16` → `100.92.0.1`.
fn address(ip: &str) -> Option<String> {
    let address = ip.split('/').next().unwrap_or_default().trim();
    Some(address.to_owned()).filter(|address| !address.is_empty())
}

fn short_name(fqdn: &str, fallback: &str) -> String {
    fqdn.split('.')
        .next()
        .filter(|label| !label.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

/// `https://api.netbird.io:443` → `api.netbird.io`.
fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?']).next().unwrap_or_default();
    let host = match host.rsplit_once(':') {
        Some((name, port)) if !name.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    Some(host.to_owned()).filter(|host| !host.is_empty())
}

fn latency_ms(latency: Option<&prost_types::Duration>) -> Option<i64> {
    let latency = latency?;
    let ms = latency.seconds * 1000 + i64::from(latency.nanos) / 1_000_000;
    (ms > 0).then_some(ms)
}

fn peer(state: &proto::PeerState) -> Peer {
    let online = state.conn_status == "Connected";
    let detail = online.then(|| {
        let path = if state.relayed { "Relayed" } else { "P2P" };
        match latency_ms(state.latency.as_ref()) {
            Some(ms) => format!("{path}, {ms} ms"),
            None => path.to_owned(),
        }
    });
    Peer {
        id: state.pub_key.clone(),
        name: short_name(&state.fqdn, &state.ip),
        dns_name: Some(state.fqdn.clone()).filter(|name| !name.is_empty()),
        ips: [address(&state.ip), address(&state.ipv6)]
            .into_iter()
            .flatten()
            .collect(),
        os: None,
        online,
        detail,
        is_exit_node: state.networks.iter().any(|range| is_default_route(range)),
    }
}

pub fn profiles(list: &[proto::Profile]) -> Vec<Profile> {
    let mut profiles: Vec<Profile> = list
        .iter()
        .map(|profile| Profile {
            // SwitchProfile takes the name.
            id: profile.name.clone(),
            name: profile.name.clone(),
            detail: None,
            active: profile.is_active,
        })
        .collect();
    profiles.sort_by_key(|profile| profile.name.to_lowercase());
    profiles
}

pub fn status(
    response: &proto::StatusResponse,
    networks: &[proto::Network],
    profiles: Result<Vec<proto::Profile>, Error>,
    config: Option<&proto::GetConfigResponse>,
) -> Status {
    let mut status = Status::new(VpnKind::NetBird);
    status.connection = connection(&response.status);
    status.version = Some(response.daemon_version.clone()).filter(|version| !version.is_empty());
    let full = response.full_status.as_ref();
    let management = full.and_then(|full| full.management_state.as_ref());
    status.network_name = management.and_then(|state| host(&state.url));

    if let Some(local) = full.and_then(|full| full.local_peer_state.as_ref())
        && !(local.fqdn.is_empty() && local.ip.is_empty())
    {
        status.device = Some(Device {
            name: short_name(&local.fqdn, &local.ip),
            dns_name: Some(local.fqdn.clone()).filter(|name| !name.is_empty()),
            ips: [address(&local.ip), address(&local.ipv6)]
                .into_iter()
                .flatten()
                .collect(),
        });
    }

    status.peers = full
        .map(|full| full.peers.iter().map(peer).collect())
        .unwrap_or_default();
    sort_peers(&mut status.peers);

    for network in networks {
        if is_default_route(&network.range) {
            status.exit_nodes.push(ExitNode {
                id: network.id.clone(),
                name: network.id.clone(),
                // Listed networks have a routing peer that is up.
                online: true,
                selected: network.selected,
            });
        } else {
            let range = if network.domains.is_empty() {
                network.range.clone()
            } else {
                network.domains.join(", ")
            };
            status.networks.push(Network {
                id: network.id.clone(),
                range,
                selected: network.selected,
            });
        }
    }
    status
        .exit_nodes
        .sort_by_key(|node| node.name.to_lowercase());
    status
        .networks
        .sort_by_key(|network| network.id.to_lowercase());

    if let Some(config) = config {
        status.toggles = vec![
            Toggle {
                key: ToggleKey::AcceptRoutes,
                on: !config.disable_client_routes,
            },
            Toggle {
                key: ToggleKey::AcceptDns,
                on: !config.disable_dns,
            },
            Toggle {
                key: ToggleKey::Ssh,
                on: config.server_ssh_allowed,
            },
            Toggle {
                key: ToggleKey::BlockIncoming,
                on: config.block_inbound,
            },
            Toggle {
                key: ToggleKey::BlockLan,
                on: config.block_lan_access,
            },
            Toggle {
                key: ToggleKey::LazyConnections,
                on: config.lazy_connection_enabled,
            },
        ];
    }

    if status.connection.is_on() {
        if let Some(state) = management.filter(|state| !state.connected && !state.error.is_empty())
        {
            status.warnings.push(format!(
                "Cannot reach the management server: {}",
                state.error
            ));
        }
        if let Some(state) = full
            .and_then(|full| full.signal_state.as_ref())
            .filter(|state| !state.connected && !state.error.is_empty())
        {
            status
                .warnings
                .push(format!("Cannot reach the signal server: {}", state.error));
        }
    }

    match profiles {
        Ok(list) => status.profiles = self::profiles(&list),
        Err(error @ Error::PermissionDenied { .. }) => status.limited = Some(error),
        Err(error) => tracing::debug!(%error, "cannot list NetBird profiles"),
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response() -> proto::StatusResponse {
        proto::StatusResponse {
            status: "Connected".into(),
            daemon_version: "0.85.1".into(),
            full_status: Some(proto::FullStatus {
                management_state: Some(proto::ManagementState {
                    url: "https://api.netbird.io:443".into(),
                    connected: false,
                    error: "timeout".into(),
                }),
                signal_state: Some(proto::SignalState {
                    url: "https://signal.netbird.io:443".into(),
                    connected: true,
                    error: String::new(),
                }),
                local_peer_state: Some(proto::LocalPeerState {
                    ip: "100.92.0.1/16".into(),
                    fqdn: "laptop.netbird.cloud".into(),
                    ..Default::default()
                }),
                peers: vec![
                    proto::PeerState {
                        ip: "100.92.0.2".into(),
                        pub_key: "key-a".into(),
                        conn_status: "Connected".into(),
                        fqdn: "server.netbird.cloud".into(),
                        latency: Some(prost_types::Duration {
                            seconds: 0,
                            nanos: 12_500_000,
                        }),
                        networks: vec!["0.0.0.0/0".into()],
                        ..Default::default()
                    },
                    proto::PeerState {
                        ip: "100.92.0.3".into(),
                        pub_key: "key-b".into(),
                        conn_status: "Connected".into(),
                        relayed: true,
                        fqdn: "phone.netbird.cloud".into(),
                        ..Default::default()
                    },
                    proto::PeerState {
                        ip: "100.92.0.4".into(),
                        pub_key: "key-c".into(),
                        conn_status: "Idle".into(),
                        fqdn: String::new(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn maps_a_connected_daemon() {
        let networks = [
            proto::Network {
                id: "exit-de".into(),
                range: "0.0.0.0/0, ::/0".into(),
                selected: true,
                ..Default::default()
            },
            proto::Network {
                id: "office".into(),
                range: "10.0.0.0/24".into(),
                selected: false,
                ..Default::default()
            },
            proto::Network {
                id: "Docs".into(),
                range: String::new(),
                domains: vec!["docs.example.com".into()],
                selected: true,
                ..Default::default()
            },
        ];
        let profiles = vec![
            proto::Profile {
                name: "work".into(),
                is_active: false,
                ..Default::default()
            },
            proto::Profile {
                name: "default".into(),
                is_active: true,
                ..Default::default()
            },
        ];
        let config = proto::GetConfigResponse {
            disable_dns: true,
            block_lan_access: true,
            ..Default::default()
        };
        let status = status(&response(), &networks, Ok(profiles), Some(&config));

        assert_eq!(status.connection, Connection::Connected);
        assert_eq!(status.version.as_deref(), Some("0.85.1"));
        assert_eq!(status.network_name.as_deref(), Some("api.netbird.io"));
        let device = status.device.as_ref().unwrap();
        assert_eq!(device.name, "laptop");
        assert_eq!(device.ips, ["100.92.0.1"]);

        let peers: Vec<_> = status
            .peers
            .iter()
            .map(|p| {
                (
                    p.name.as_str(),
                    p.online,
                    p.detail.as_deref(),
                    p.is_exit_node,
                )
            })
            .collect();
        assert_eq!(
            peers,
            [
                ("phone", true, Some("Relayed"), false),
                ("server", true, Some("P2P, 12 ms"), true),
                ("100.92.0.4", false, None, false),
            ]
        );

        assert_eq!(status.exit_nodes.len(), 1);
        assert!(status.exit_nodes[0].selected);
        let networks: Vec<_> = status
            .networks
            .iter()
            .map(|n| (n.id.as_str(), n.range.as_str(), n.selected))
            .collect();
        assert_eq!(
            networks,
            [
                ("Docs", "docs.example.com", true),
                ("office", "10.0.0.0/24", false)
            ]
        );

        assert_eq!(
            status
                .profiles
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["default", "work"]
        );
        assert!(status.profiles[0].active);

        assert_eq!(status.toggle(ToggleKey::AcceptDns), Some(false));
        assert_eq!(status.toggle(ToggleKey::AcceptRoutes), Some(true));
        assert_eq!(status.toggle(ToggleKey::BlockLan), Some(true));
        assert_eq!(
            status.warnings,
            ["Cannot reach the management server: timeout"]
        );
    }

    #[test]
    fn maps_daemon_states() {
        for (state, expected) in [
            ("Idle", Connection::Disconnected),
            ("Connecting", Connection::Connecting),
            ("NeedsLogin", Connection::NeedsLogin { url: None }),
            ("SessionExpired", Connection::NeedsLogin { url: None }),
            ("LoginFailed", Connection::NeedsLogin { url: None }),
            ("Whatever", Connection::Disconnected),
        ] {
            assert_eq!(connection(state), expected, "{state}");
        }
    }

    #[test]
    fn an_idle_daemon_has_little_to_show() {
        let response = proto::StatusResponse {
            status: "Idle".into(),
            ..Default::default()
        };
        let refused = Error::PermissionDenied {
            message: "not yours".into(),
            fix: None,
        };
        let status = status(&response, &[], Err(refused.clone()), None);
        assert_eq!(status.connection, Connection::Disconnected);
        assert!(status.device.is_none() && status.peers.is_empty() && status.toggles.is_empty());
        assert_eq!(status.limited, Some(refused));
        let status = super::status(&response, &[], Err(Error::Daemon("x".into())), None);
        assert_eq!(status.limited, None);
    }

    #[test]
    fn helpers() {
        assert!(is_default_route("::/0"));
        assert!(is_default_route("10.0.0.0/8, 0.0.0.0/0"));
        assert!(!is_default_route("10.0.0.0/8"));
        assert_eq!(
            host("https://nb.example.com:33073/x").as_deref(),
            Some("nb.example.com")
        );
        assert_eq!(host("nb.example.com").as_deref(), Some("nb.example.com"));
        assert_eq!(host("").as_deref(), None);
        assert_eq!(address("").as_deref(), None);
        assert_eq!(
            latency_ms(Some(&prost_types::Duration {
                seconds: 0,
                nanos: 0
            })),
            None
        );
        assert_eq!(
            latency_ms(Some(&prost_types::Duration {
                seconds: 1,
                nanos: 0
            })),
            Some(1000)
        );
    }
}
