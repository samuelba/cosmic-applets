//! Turns tailscaled's JSON into the applet's model.

use cosmic_vpn_core::{
    Connection, Device, Error, ExitNode, Peer, Profile, Status, Toggle, ToggleKey, VpnKind,
    sort_peers,
};

use crate::types::{PeerJson, PrefsJson, ProfileJson, StatusJson};

pub fn connection(status: &StatusJson) -> Connection {
    match status.backend_state.as_str() {
        "Running" => Connection::Connected,
        "Starting" => Connection::Connecting,
        "NeedsLogin" => Connection::NeedsLogin {
            url: Some(status.auth_url.clone()).filter(|url| !url.is_empty()),
        },
        "NeedsMachineAuth" => Connection::NeedsApproval,
        // Stopped, NoState and InUseOtherUser.
        _ => Connection::Disconnected,
    }
}

/// The first label of a MagicDNS name, which is unique in the tailnet, unlike the host name.
fn short_name(peer: &PeerJson) -> String {
    peer.dns_name
        .split('.')
        .next()
        .filter(|label| !label.is_empty())
        .unwrap_or(&peer.host_name)
        .to_owned()
}

fn dns_name(peer: &PeerJson) -> Option<String> {
    Some(peer.dns_name.trim_end_matches('.').to_owned()).filter(|name| !name.is_empty())
}

fn detail(peer: &PeerJson) -> Option<String> {
    if !peer.online {
        return None;
    }
    if !peer.cur_addr.is_empty() {
        Some("Direct".to_owned())
    } else if peer.active && !peer.relay.is_empty() {
        Some(format!("Relayed ({})", peer.relay))
    } else {
        None
    }
}

fn peer(json: &PeerJson) -> Peer {
    Peer {
        id: json.id.clone(),
        name: short_name(json),
        dns_name: dns_name(json),
        ips: json.tailscale_ips.clone().unwrap_or_default(),
        os: Some(json.os.clone()).filter(|os| !os.is_empty()),
        online: json.online,
        detail: detail(json),
        is_exit_node: json.exit_node,
    }
}

pub fn profiles(list: &[ProfileJson], current: &str) -> Vec<Profile> {
    let mut profiles: Vec<Profile> = list
        .iter()
        .map(|profile| {
            let user = &profile.user_profile;
            let name = [&user.login_name, &profile.name, &user.display_name]
                .into_iter()
                .find(|name| !name.is_empty())
                .cloned()
                .unwrap_or_else(|| profile.id.clone());
            let network = &profile.network_profile;
            let detail = [
                &network.display_name,
                &network.domain_name,
                &network.magic_dns_name,
            ]
            .into_iter()
            .find(|name| !name.is_empty())
            .cloned();
            Profile {
                id: profile.id.clone(),
                name,
                detail,
                active: profile.id == current,
            }
        })
        .collect();
    profiles.sort_by_key(|profile| profile.name.to_lowercase());
    profiles
}

/// Builds the status. `profiles` is an error when tailscaled refuses to list them, which it
/// does to anyone but its operator.
pub fn status(
    json: &StatusJson,
    prefs: Option<&PrefsJson>,
    profiles: Result<Vec<Profile>, Error>,
) -> Status {
    let mut status = Status::new(VpnKind::Tailscale);
    status.connection = connection(json);
    status.version = Some(
        json.version
            .split('-')
            .next()
            .unwrap_or_default()
            .to_owned(),
    )
    .filter(|version| !version.is_empty());
    status.network_name = json
        .current_tailnet
        .as_ref()
        .map(|tailnet| tailnet.name.clone())
        .filter(|name| !name.is_empty());
    status.device = json.this.as_ref().map(|this| Device {
        name: short_name(this),
        dns_name: dns_name(this),
        ips: this.tailscale_ips.clone().unwrap_or_default(),
    });

    let peers: Vec<&PeerJson> = json.peer.iter().flat_map(|peers| peers.values()).collect();
    status.peers = peers.iter().map(|json| peer(json)).collect();
    sort_peers(&mut status.peers);

    let chosen = prefs
        .map(|prefs| prefs.exit_node_id.as_str())
        .unwrap_or_default();
    status.exit_nodes = peers
        .iter()
        .filter(|peer| peer.exit_node_option)
        .map(|json| ExitNode {
            id: json.id.clone(),
            name: short_name(json),
            online: json.online,
            selected: json.exit_node || (!chosen.is_empty() && json.id == chosen),
        })
        .collect();
    status
        .exit_nodes
        .sort_by_key(|node| node.name.to_lowercase());

    if let Some(prefs) = prefs {
        status.toggles = vec![
            Toggle {
                key: ToggleKey::AcceptRoutes,
                on: prefs.route_all,
            },
            Toggle {
                key: ToggleKey::AcceptDns,
                on: prefs.corp_dns,
            },
            Toggle {
                key: ToggleKey::Ssh,
                on: prefs.run_ssh,
            },
            Toggle {
                key: ToggleKey::BlockIncoming,
                on: prefs.shields_up,
            },
            Toggle {
                key: ToggleKey::ExitNodeAllowLan,
                on: prefs.exit_node_allow_lan_access,
            },
        ];
    }

    // "Tailscale is stopped." repeats the connection state.
    status.warnings = json
        .health
        .iter()
        .flatten()
        .filter(|warning| {
            !(status.connection == Connection::Disconnected && warning.contains("stopped"))
        })
        .cloned()
        .collect();

    match profiles {
        Ok(profiles) => status.profiles = profiles,
        Err(error @ Error::PermissionDenied { .. }) => status.limited = Some(error),
        Err(error) => tracing::debug!(%error, "cannot list Tailscale accounts"),
    }
    status
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = r#"{
        "Version": "1.106.5-t1234",
        "BackendState": "Running",
        "AuthURL": "",
        "TailscaleIPs": ["100.64.0.1"],
        "Self": {"ID": "nSELF", "HostName": "laptop", "DNSName": "laptop.tail1.ts.net.",
                 "TailscaleIPs": ["100.64.0.1", "fd7a::1"], "Online": true},
        "Health": ["Some warning"],
        "CurrentTailnet": {"Name": "me@example.com", "MagicDNSSuffix": "tail1.ts.net"},
        "Peer": {
            "key1": {"ID": "nA", "HostName": "Server", "DNSName": "server.tail1.ts.net.", "OS": "linux",
                     "TailscaleIPs": ["100.64.0.2"], "Online": true, "Active": true, "CurAddr": "1.2.3.4:41641",
                     "ExitNodeOption": true, "ExitNode": false},
            "key2": {"ID": "nB", "HostName": "phone", "DNSName": "phone-1.tail1.ts.net.", "OS": "android",
                     "TailscaleIPs": ["100.64.0.3"], "Online": true, "Active": true, "Relay": "fra",
                     "ExitNodeOption": true, "ExitNode": true},
            "key3": {"ID": "nC", "HostName": "old", "DNSName": "", "OS": "", "Online": false}
        }
    }"#;

    fn json() -> StatusJson {
        serde_json::from_str(STATUS).unwrap()
    }

    #[test]
    fn maps_a_running_tailnet() {
        let prefs = PrefsJson {
            route_all: true,
            exit_node_id: "nB".into(),
            ..PrefsJson::default()
        };
        let status = status(&json(), Some(&prefs), Ok(Vec::new()));
        assert_eq!(status.connection, Connection::Connected);
        assert_eq!(status.version.as_deref(), Some("1.106.5"));
        assert_eq!(status.network_name.as_deref(), Some("me@example.com"));
        let device = status.device.as_ref().unwrap();
        assert_eq!(device.name, "laptop");
        assert_eq!(device.dns_name.as_deref(), Some("laptop.tail1.ts.net"));
        assert_eq!(device.ips.len(), 2);

        let names: Vec<_> = status.peers.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["phone-1", "server", "old"]);
        assert_eq!(status.peers[0].detail.as_deref(), Some("Relayed (fra)"));
        assert!(status.peers[0].is_exit_node);
        assert_eq!(status.peers[1].detail.as_deref(), Some("Direct"));
        assert_eq!(status.peers[1].os.as_deref(), Some("linux"));
        assert_eq!(status.peers[2].detail, None);
        assert_eq!(status.peers[2].os, None);

        assert_eq!(status.exit_nodes.len(), 2);
        assert_eq!(status.selected_exit_node().unwrap().id, "nB");
        assert_eq!(status.toggle(ToggleKey::AcceptRoutes), Some(true));
        assert_eq!(status.toggle(ToggleKey::Ssh), Some(false));
        assert_eq!(status.warnings, ["Some warning"]);
        assert_eq!(status.limited, None);
    }

    #[test]
    fn maps_backend_states() {
        let mut json = StatusJson::default();
        for (state, expected) in [
            ("Starting", Connection::Connecting),
            ("Stopped", Connection::Disconnected),
            ("NoState", Connection::Disconnected),
            ("NeedsMachineAuth", Connection::NeedsApproval),
            ("NeedsLogin", Connection::NeedsLogin { url: None }),
        ] {
            json.backend_state = state.into();
            assert_eq!(connection(&json), expected, "{state}");
        }
        json.auth_url = "https://login.tailscale.com/a/x".into();
        assert_eq!(
            connection(&json),
            Connection::NeedsLogin {
                url: Some("https://login.tailscale.com/a/x".into())
            }
        );
    }

    #[test]
    fn a_stopped_tailnet_hides_the_stopped_warning() {
        let json: StatusJson = serde_json::from_str(
            r#"{"BackendState": "Stopped", "Health": ["Tailscale is stopped.", "No relay"]}"#,
        )
        .unwrap();
        let status = status(&json, None, Ok(Vec::new()));
        assert_eq!(status.warnings, ["No relay"]);
        assert!(status.toggles.is_empty());
        assert!(status.device.is_none());
    }

    #[test]
    fn refused_profiles_limit_the_status() {
        let refused = Error::PermissionDenied {
            message: "no".into(),
            fix: None,
        };
        let status = status(&json(), None, Err(refused.clone()));
        assert_eq!(status.limited, Some(refused));
        let status = super::status(&json(), None, Err(Error::Daemon("x".into())));
        assert_eq!(status.limited, None);
    }

    #[test]
    fn names_profiles() {
        let list: Vec<ProfileJson> = serde_json::from_str(
            r#"[
                {"ID": "b", "Name": "work@corp.com", "NetworkProfile": {"DomainName": "corp.com"},
                 "UserProfile": {"LoginName": "work@corp.com"}},
                {"ID": "a", "Name": "", "NetworkProfile": {}, "UserProfile": {}}
            ]"#,
        )
        .unwrap();
        let profiles = profiles(&list, "b");
        assert_eq!(profiles[0].name, "a");
        assert_eq!(profiles[0].detail, None);
        assert!(!profiles[0].active);
        assert_eq!(profiles[1].name, "work@corp.com");
        assert_eq!(profiles[1].detail.as_deref(), Some("corp.com"));
        assert!(profiles[1].active);
    }
}
