//! The parts of tailscaled's JSON the applet reads. Field names are the Go ones.

#![allow(clippy::struct_excessive_bools, clippy::struct_field_names)]

use std::collections::BTreeMap;

use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct StatusJson {
    pub version: String,
    pub backend_state: String,
    #[serde(rename = "AuthURL")]
    pub auth_url: String,
    #[serde(rename = "Self")]
    pub this: Option<PeerJson>,
    pub health: Option<Vec<String>>,
    pub current_tailnet: Option<TailnetJson>,
    pub peer: Option<BTreeMap<String, PeerJson>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TailnetJson {
    pub name: String,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PeerJson {
    /// The stable node ID, e.g. `nXXXXCNTRL`.
    #[serde(rename = "ID")]
    pub id: String,
    pub host_name: String,
    #[serde(rename = "DNSName")]
    pub dns_name: String,
    #[serde(rename = "OS")]
    pub os: String,
    #[serde(rename = "TailscaleIPs")]
    pub tailscale_ips: Option<Vec<String>>,
    pub online: bool,
    pub active: bool,
    pub exit_node: bool,
    pub exit_node_option: bool,
    /// The DERP region it relays through, e.g. `fra`.
    pub relay: String,
    /// The direct address, empty unless traffic goes peer to peer.
    pub cur_addr: String,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PrefsJson {
    pub want_running: bool,
    pub logged_out: bool,
    pub route_all: bool,
    #[serde(rename = "CorpDNS")]
    pub corp_dns: bool,
    #[serde(rename = "RunSSH")]
    pub run_ssh: bool,
    pub shields_up: bool,
    #[serde(rename = "ExitNodeID")]
    pub exit_node_id: String,
    #[serde(rename = "ExitNodeIP")]
    pub exit_node_ip: String,
    #[serde(rename = "ExitNodeAllowLANAccess")]
    pub exit_node_allow_lan_access: bool,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ProfileJson {
    #[serde(rename = "ID")]
    pub id: String,
    pub name: String,
    pub network_profile: NetworkProfileJson,
    pub user_profile: UserProfileJson,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct NetworkProfileJson {
    #[serde(rename = "MagicDNSName")]
    pub magic_dns_name: String,
    pub domain_name: String,
    pub display_name: String,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct UserProfileJson {
    pub login_name: String,
    pub display_name: String,
}

/// A file waiting in the Taildrop inbox.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct WaitingFileJson {
    pub name: String,
    pub size: u64,
}

/// A peer that accepts files.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct FileTargetJson {
    pub node: NodeJson,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct NodeJson {
    #[serde(rename = "StableID")]
    pub stable_id: String,
    pub name: String,
    pub computed_name: String,
    pub online: Option<bool>,
}
