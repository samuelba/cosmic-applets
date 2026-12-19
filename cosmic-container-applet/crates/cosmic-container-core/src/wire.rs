//! The Docker Engine API's answers as they come, in the shape that Docker and Podman share.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::Error;

pub fn parse<T: DeserializeOwned>(what: &str, bytes: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(bytes).map_err(|error| Error::Protocol(format!("{what}: {error}")))
}

/// `GET /version`
#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Version {
    pub version: String,
    pub api_version: String,
}

/// One entry of `GET /containers/json?all=1`. Only its ID is used: the rest comes from
/// inspecting it, which tells more and is the same for Docker and Podman.
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct Listed {
    #[serde(rename = "Id")]
    pub id: String,
}

/// `GET /containers/{id}/json`
#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Inspect {
    pub id: String,
    /// With a leading slash.
    pub name: String,
    pub created: String,
    pub state: InspectState,
    pub config: InspectConfig,
    pub network_settings: NetworkSettings,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct InspectState {
    pub status: String,
    #[serde(rename = "OOMKilled")]
    pub oom_killed: bool,
    pub exit_code: i64,
    pub error: String,
    pub started_at: String,
    pub finished_at: String,
    pub health: Option<HealthState>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct HealthState {
    pub status: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct InspectConfig {
    pub image: String,
    pub labels: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct NetworkSettings {
    /// By `port/protocol`; `None` for a port that is exposed but not published.
    pub ports: Option<BTreeMap<String, Option<Vec<Binding>>>>,
    pub networks: Option<BTreeMap<String, Network>>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Binding {
    pub host_ip: String,
    pub host_port: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct Network {
    #[serde(rename = "IPAddress")]
    pub ip_address: String,
    #[serde(rename = "GlobalIPv6Address")]
    pub global_ipv6_address: String,
}

/// `GET /containers/{id}/stats?stream=false&one-shot=true`
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct Stats {
    pub cpu_stats: CpuStats,
    pub memory_stats: MemoryStats,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct CpuStats {
    pub cpu_usage: CpuUsage,
    pub system_cpu_usage: u64,
    pub online_cpus: u32,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct CpuUsage {
    pub total_usage: u64,
    pub percpu_usage: Option<Vec<u64>>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct MemoryStats {
    pub usage: u64,
    pub limit: u64,
    pub stats: Option<BTreeMap<String, serde_json::Value>>,
}

/// `GET /system/df`. Docker 29 adds the `…Usage` totals; Podman and older Docker leave them out.
#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Df {
    pub layers_size: i64,
    pub images: Option<Vec<DfImage>>,
    pub containers: Option<Vec<DfContainer>>,
    pub volumes: Option<Vec<DfVolume>>,
    pub build_cache: Option<Vec<DfCache>>,
    pub image_usage: Option<DfTotal>,
    pub container_usage: Option<DfTotal>,
    pub volume_usage: Option<DfTotal>,
    pub build_cache_usage: Option<DfTotal>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct DfTotal {
    pub total_count: i64,
    pub total_size: i64,
    pub reclaimable: i64,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct DfImage {
    /// How many containers use it, or -1 when not counted.
    pub containers: i64,
    pub size: i64,
    pub shared_size: i64,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct DfContainer {
    pub size_rw: i64,
    pub state: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct DfVolume {
    pub usage_data: Option<VolumeUsage>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct VolumeUsage {
    pub ref_count: i64,
    /// -1 when not measured.
    pub size: i64,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct DfCache {
    pub size: i64,
    pub in_use: bool,
    pub shared: bool,
}

/// `POST /images/prune` and `POST /build/prune`
#[derive(Debug, Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Pruned {
    pub space_reclaimed: u64,
}

/// One line of `GET /events`.
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct Event {
    #[serde(rename = "Type")]
    pub kind: String,
    #[serde(rename = "Action")]
    pub action: String,
    #[serde(rename = "Actor")]
    pub actor: Actor,
    pub time: i64,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct Actor {
    #[serde(rename = "ID")]
    pub id: String,
    #[serde(rename = "Attributes")]
    pub attributes: BTreeMap<String, serde_json::Value>,
}

impl Actor {
    /// An attribute as text, whether the engine sent a string or a number.
    pub fn attribute(&self, key: &str) -> Option<String> {
        match self.attributes.get(key)? {
            serde_json::Value::String(text) => Some(text.clone()),
            serde_json::Value::Null => None,
            other => Some(other.to_string()),
        }
    }
}
