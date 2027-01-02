use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StatusArgs {
    pub refresh: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct UseContextArgs {
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ListArgs {
    pub all: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct IdArgs {
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct InspectArgs {
    pub kind: String,
    pub id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct WindowArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StatsArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct StreamArgs {
    #[serde(rename = "streamId")]
    pub stream_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ExecWriteArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub data: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ExecResizeArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    pub cols: i64,
    pub rows: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ExecCloseArgs {
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DiskCategory {
    pub count: i64,
    pub active: i64,
    pub size: i64,
    pub reclaimable: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct VolumeDisk {
    pub name: String,
    pub size: i64,
    #[serde(rename = "refCount")]
    pub ref_count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct DiskUsage {
    #[serde(rename = "takenAt")]
    pub taken_at: String,
    #[serde(rename = "durationMs")]
    pub duration_ms: i64,
    pub total: i64,
    pub images: DiskCategory,
    pub containers: DiskCategory,
    pub volumes: DiskCategory,
    #[serde(rename = "buildCache")]
    pub build_cache: DiskCategory,
    #[serde(rename = "volumeSizes", deserialize_with = "crate::null_default")]
    pub volume_sizes: Vec<VolumeDisk>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ContainerSize {
    #[serde(rename = "sizeRw")]
    pub size_rw: i64,
    #[serde(rename = "sizeRootFs")]
    pub size_root_fs: i64,
    #[serde(rename = "takenAt")]
    pub taken_at: String,
    #[serde(rename = "durationMs")]
    pub duration_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Resources {
    #[serde(rename = "cpuShares")]
    pub cpu_shares: i64,
    #[serde(rename = "nanoCpus")]
    pub nano_cpus: i64,
    #[serde(rename = "cpuQuota")]
    pub cpu_quota: i64,
    #[serde(rename = "cpuPeriod")]
    pub cpu_period: i64,
    #[serde(rename = "cpusetCpus")]
    pub cpuset_cpus: String,
    #[serde(rename = "cpusetMems")]
    pub cpuset_mems: String,
    pub memory: i64,
    #[serde(rename = "memorySwap")]
    pub memory_swap: i64,
    #[serde(rename = "memoryReservation")]
    pub memory_reservation: i64,
    #[serde(rename = "blkioWeight")]
    pub blkio_weight: i64,
    #[serde(rename = "pidsLimit")]
    pub pids_limit: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestartPolicy {
    pub name: String,
    #[serde(rename = "maxRetries")]
    pub max_retries: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct EditNetwork {
    pub name: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub aliases: Vec<String>,
    pub ipv4: String,
    pub ipv6: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct InPlaceSpec {
    pub name: String,
    pub resources: Resources,
    pub restart: RestartPolicy,
    #[serde(deserialize_with = "crate::null_default")]
    pub networks: Vec<EditNetwork>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct PortBinding {
    #[serde(rename = "containerPort")]
    pub container_port: i64,
    pub proto: String,
    #[serde(rename = "hostIp")]
    pub host_ip: String,
    #[serde(rename = "hostPort")]
    pub host_port: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct EditMount {
    pub key: String,
    pub r#type: String,
    pub source: String,
    pub target: String,
    #[serde(rename = "readOnly")]
    pub read_only: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RecreateSpec {
    pub image: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub cmd: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub entrypoint: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub env: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub labels: BTreeMap<String, String>,
    pub user: String,
    pub hostname: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub ports: Vec<PortBinding>,
    #[serde(deserialize_with = "crate::null_default")]
    pub mounts: Vec<EditMount>,
    #[serde(rename = "capAdd", deserialize_with = "crate::null_default")]
    pub cap_add: Vec<String>,
    #[serde(rename = "capDrop", deserialize_with = "crate::null_default")]
    pub cap_drop: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct AnonVolume {
    pub name: String,
    pub destination: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct EditSpec {
    pub id: String,
    pub state: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
    #[serde(rename = "inPlace")]
    pub in_place: InPlaceSpec,
    pub recreate: RecreateSpec,
    #[serde(rename = "networkMode")]
    pub network_mode: String,
    pub managed: String,
    #[serde(rename = "autoRemove")]
    pub auto_remove: bool,
    pub origin: String,
    #[serde(rename = "originName")]
    pub origin_name: String,
    #[serde(rename = "anonymousVolumes", deserialize_with = "crate::null_default")]
    pub anonymous_volumes: Vec<AnonVolume>,
    #[serde(deserialize_with = "crate::null_default")]
    pub dependents: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub preserved: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct UpdateArgs {
    pub id: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
    pub spec: InPlaceSpec,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct UpdateResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub applied: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RecreateArgs {
    pub id: String,
    #[serde(rename = "baseHash")]
    pub base_hash: String,
    #[serde(rename = "inPlace")]
    pub in_place: InPlaceSpec,
    pub recreate: RecreateSpec,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RecreateResult {
    pub id: String,
    pub name: String,
    #[serde(rename = "oldId")]
    pub old_id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Endpoint {
    pub context: String,
    pub host: String,
    pub source: String,
    pub secure: bool,
    pub remote: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ContextInfo {
    pub name: String,
    pub host: String,
    pub description: String,
    pub current: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ChangedEvent {
    #[serde(deserialize_with = "crate::null_default")]
    pub kinds: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct ExecOpenArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    #[serde(rename = "terminalId")]
    pub terminal_id: String,
    #[serde(rename = "containerId")]
    pub container_id: String,
    pub cols: i64,
    pub rows: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ExecOpenResult {
    pub shell: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LogLine {
    pub stream: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ts: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct LogsEvent {
    #[serde(rename = "streamId")]
    pub stream_id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub lines: Vec<LogLine>,
    pub ended: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct LogsOpenArgs {
    #[serde(rename = "windowKey")]
    pub window_key: String,
    #[serde(rename = "streamId")]
    pub stream_id: String,
    #[serde(rename = "containerId")]
    pub container_id: String,
    pub tail: i64,
    pub timestamps: bool,
    pub follow: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct EngineInfo {
    pub version: String,
    #[serde(rename = "apiVersion")]
    pub api_version: String,
    pub os: String,
    pub arch: String,
    #[serde(rename = "operatingSystem")]
    pub operating_system: String,
    #[serde(rename = "kernelVersion")]
    pub kernel_version: String,
    pub cpus: i64,
    #[serde(rename = "memTotal")]
    pub mem_total: i64,
    pub containers: i64,
    pub running: i64,
    pub paused: i64,
    pub stopped: i64,
    pub images: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Status {
    pub state: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    pub endpoint: Endpoint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineInfo>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Port {
    pub ip: String,
    #[serde(rename = "privatePort")]
    pub private_port: i64,
    #[serde(rename = "publicPort")]
    pub public_port: i64,
    pub r#type: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    #[serde(rename = "imageId")]
    pub image_id: String,
    pub state: String,
    pub status: String,
    pub created: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub ports: Vec<Port>,
    #[serde(rename = "composeProject")]
    pub compose_project: String,
    #[serde(rename = "composeService")]
    pub compose_service: String,
    pub origin: String,
    #[serde(rename = "originName")]
    pub origin_name: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub networks: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Image {
    pub id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub tags: Vec<String>,
    pub size: i64,
    pub created: i64,
    pub containers: i64,
    pub dangling: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Volume {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    pub scope: String,
    pub created: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub labels: BTreeMap<String, String>,
    #[serde(rename = "usedBy", deserialize_with = "crate::null_default")]
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Network {
    pub id: String,
    pub name: String,
    pub driver: String,
    pub scope: String,
    pub internal: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub subnets: Vec<String>,
    pub containers: i64,
    pub builtin: bool,
    #[serde(rename = "usedBy", deserialize_with = "crate::null_default")]
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct Mount {
    pub r#type: String,
    pub name: String,
    pub source: String,
    pub destination: String,
    pub mode: String,
    pub rw: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct NetworkAttachment {
    pub network: String,
    #[serde(rename = "ipAddress")]
    pub ip_address: String,
    pub gateway: String,
    #[serde(rename = "macAddress")]
    pub mac_address: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub aliases: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct ContainerDetail {
    pub container: Container,
    #[serde(deserialize_with = "crate::null_default")]
    pub command: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub entrypoint: Vec<String>,
    #[serde(deserialize_with = "crate::null_default")]
    pub env: Vec<String>,
    #[serde(rename = "workingDir")]
    pub working_dir: String,
    pub user: String,
    #[serde(rename = "restartPolicy")]
    pub restart_policy: String,
    pub health: String,
    #[serde(rename = "startedAt")]
    pub started_at: String,
    #[serde(rename = "finishedAt")]
    pub finished_at: String,
    #[serde(rename = "exitCode")]
    pub exit_code: i64,
    pub tty: bool,
    #[serde(deserialize_with = "crate::null_default")]
    pub mounts: Vec<Mount>,
    #[serde(deserialize_with = "crate::null_default")]
    pub labels: BTreeMap<String, String>,
    #[serde(
        rename = "networkAttachments",
        deserialize_with = "crate::null_default"
    )]
    pub network_attachments: Vec<NetworkAttachment>,
    pub raw: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct InspectResult {
    pub raw: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestoreItem {
    pub id: String,
    pub name: String,
    pub image: String,
    #[serde(rename = "composeProject")]
    pub compose_project: String,
    #[serde(rename = "composeService")]
    pub compose_service: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestoreState {
    pub state: String,
    #[serde(rename = "engineId")]
    pub engine_id: String,
    pub context: String,
    #[serde(rename = "detectedAt")]
    pub detected_at: i64,
    #[serde(rename = "bootAt")]
    pub boot_at: i64,
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<RestoreItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RestoreArgs {
    #[serde(rename = "engineId")]
    pub engine_id: String,
    #[serde(deserialize_with = "crate::null_default")]
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
#[serde(default)]
pub struct RestoreDismissArgs {
    #[serde(rename = "engineId")]
    pub engine_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestoreResultItem {
    pub id: String,
    pub name: String,
    pub ok: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct RestoreResult {
    #[serde(deserialize_with = "crate::null_default")]
    pub items: Vec<RestoreResultItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StatsSample {
    pub id: String,
    #[serde(rename = "cpuPercent")]
    pub cpu_percent: f64,
    #[serde(rename = "memUsage")]
    pub mem_usage: u64,
    #[serde(rename = "memLimit")]
    pub mem_limit: u64,
    #[serde(rename = "memPercent")]
    pub mem_percent: f64,
    #[serde(rename = "netRx")]
    pub net_rx: u64,
    #[serde(rename = "netTx")]
    pub net_tx: u64,
    #[serde(rename = "blockRead")]
    pub block_read: u64,
    #[serde(rename = "blockWrite")]
    pub block_write: u64,
    pub pids: u64,
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "strict", serde(deny_unknown_fields))]
pub struct StatsEvent {
    #[serde(deserialize_with = "crate::null_default")]
    pub samples: Vec<StatsSample>,
}
