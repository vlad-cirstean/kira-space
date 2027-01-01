//! One sample of a container's stats stream, counted as the docker CLI counts it.

use std::collections::BTreeMap;

use kira_wire::docker::StatsSample;
use serde::Deserialize;
use serde_json::Value;

use crate::raw;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Response {
    read: String,
    cpu_stats: Cpu,
    precpu_stats: Cpu,
    memory_stats: Memory,
    pids_stats: Pids,
    networks: BTreeMap<String, Interface>,
    blkio_stats: Blkio,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Cpu {
    cpu_usage: CpuUsage,
    system_cpu_usage: u64,
    online_cpus: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct CpuUsage {
    total_usage: u64,
    percpu_usage: Vec<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Memory {
    usage: u64,
    limit: u64,
    stats: BTreeMap<String, u64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Pids {
    current: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Interface {
    rx_bytes: u64,
    tx_bytes: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Blkio {
    io_service_bytes_recursive: Vec<BlkioEntry>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct BlkioEntry {
    op: String,
    value: u64,
}

/// The nearest `f64`, exact up to 2^53.
fn float(count: u64) -> f64 {
    let half = |part: u64| f64::from(u32::try_from(part).unwrap_or(u32::MAX));
    half(count >> 32) * 4_294_967_296.0 + half(count & 0xffff_ffff)
}

/// The CLI's Unix formula over the sample's own previous reading; 0 without one.
fn cpu_percent(current: &Cpu, previous: &Cpu) -> f64 {
    let (total, before) = (
        current.cpu_usage.total_usage,
        previous.cpu_usage.total_usage,
    );
    if previous.system_cpu_usage == 0
        || total <= before
        || current.system_cpu_usage <= previous.system_cpu_usage
    {
        return 0.0;
    }
    let mut cpus = float(current.online_cpus);
    if current.online_cpus == 0 {
        cpus = float(u64::try_from(current.cpu_usage.percpu_usage.len()).unwrap_or_default());
    }
    let system = float(current.system_cpu_usage - previous.system_cpu_usage);
    float(total - before) / system * cpus * 100.0
}

/// Usage less the inactive file cache: cgroup v1 calls it `total_inactive_file`, v2
/// `inactive_file`.
fn used_bytes(memory: &Memory) -> u64 {
    let cache = memory
        .stats
        .get("total_inactive_file")
        .or_else(|| memory.stats.get("inactive_file"))
        .copied()
        .unwrap_or_default();
    memory.usage.saturating_sub(cache)
}

/// `None` for a message that is no stats sample.
pub fn sample(id: &str, message: Value) -> Option<StatsSample> {
    let response: Response = raw::read(message)?;
    let used = used_bytes(&response.memory_stats);
    let limit = response.memory_stats.limit;
    let mut sample = StatsSample {
        id: id.to_owned(),
        cpu_percent: cpu_percent(&response.cpu_stats, &response.precpu_stats),
        mem_usage: used,
        mem_limit: limit,
        pids: response.pids_stats.current,
        at: kira_base::time::iso_to_ms(&response.read).unwrap_or_default(),
        ..StatsSample::default()
    };
    if limit > 0 {
        sample.mem_percent = float(used) / float(limit) * 100.0;
    }
    for interface in response.networks.values() {
        sample.net_rx += interface.rx_bytes;
        sample.net_tx += interface.tx_bytes;
    }
    for entry in &response.blkio_stats.io_service_bytes_recursive {
        if entry.op.eq_ignore_ascii_case("read") {
            sample.block_read += entry.value;
        } else if entry.op.eq_ignore_ascii_case("write") {
            sample.block_write += entry.value;
        }
    }
    Some(sample)
}
