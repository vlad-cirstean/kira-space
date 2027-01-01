//! One sample of a container's stats stream, counted as the docker CLI counts it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use http_body_util::BodyExt as _;
use kira_base::clock::deadline;
use kira_base::sync::lock;
use kira_process::lines::{Lines, MAX_LINE};
use kira_service::Ctx;
use kira_wire::channels::DOCKER_STATS;
use kira_wire::docker::{StatsEvent, StatsSample};
use serde::Deserialize;
use serde_json::Value;
use tokio::time::interval_at;
use tokio_util::sync::CancellationToken;

use crate::engine::{Engine, EngineError, escape};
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

const EMIT_EVERY: Duration = Duration::from_secs(1);

type Latest = Arc<Mutex<Option<StatsSample>>>;

/// One engine stream of one container, shared by every window that shows it.
struct Feed {
    token: CancellationToken,
    latest: Latest,
}

struct Window {
    ids: Vec<String>,
    /// Ends the window's ticker.
    token: CancellationToken,
}

#[derive(Default)]
struct Subscriptions {
    windows: HashMap<String, Window>,
    feeds: HashMap<String, Feed>,
}

/// Each window gets the latest sample of its containers once a second, nothing when there is none.
pub struct Hub {
    ctx: Ctx,
    engine: Arc<Engine>,
    held: Arc<Mutex<Subscriptions>>,
}

impl Hub {
    pub fn new(ctx: Ctx, engine: Arc<Engine>) -> Self {
        Self {
            ctx,
            engine,
            held: Arc::default(),
        }
    }

    /// Replaces what the window shows; none ends its subscription.
    pub fn subscribe(&self, window: &str, ids: Vec<String>) {
        let mut held = lock(&self.held);
        if ids.is_empty() {
            drop_window(&mut held, window);
        } else if let Some(open) = held.windows.get_mut(window) {
            open.ids = ids;
        } else {
            let (ctx, token) = self.ctx.cancellable();
            let open = Window {
                ids,
                token: token.clone(),
            };
            held.windows.insert(window.to_owned(), open);
            self.tick(&ctx, window.to_owned(), token);
        }
        self.reconcile(&mut held);
    }

    pub fn unsubscribe(&self, window: &str) {
        let mut held = lock(&self.held);
        drop_window(&mut held, window);
        self.reconcile(&mut held);
    }

    /// Ends every subscription, for an engine switch and the stop.
    pub fn reset(&self) {
        let mut held = lock(&self.held);
        for (_, window) in held.windows.drain() {
            window.token.cancel();
        }
        self.reconcile(&mut held);
    }

    /// Starts a stream for each wanted container and ends those nobody wants.
    fn reconcile(&self, held: &mut Subscriptions) {
        let wanted: HashSet<&String> = held.windows.values().flat_map(|w| &w.ids).collect();
        held.feeds.retain(|id, feed| {
            let keeps = wanted.contains(id);
            if !keeps {
                feed.token.cancel();
            }
            keeps
        });
        for id in wanted {
            if !held.feeds.contains_key(id) {
                let feed = self.feed(id.clone());
                held.feeds.insert(id.clone(), feed);
            }
        }
    }

    fn feed(&self, id: String) -> Feed {
        let (_, token) = self.ctx.cancellable();
        let latest: Latest = Arc::default();
        let (engine, held) = (self.engine.clone(), self.held.clone());
        let (stop, into) = (token.clone(), latest.clone());
        self.ctx.spawn("docker stats", async move {
            tokio::select! {
                () = stop.cancelled() => {}
                // A stream that ends is opened again by the next change of subscriptions.
                _ended = follow(&engine, &id, &into) => {}
            }
            let mut held = lock(&held);
            if held
                .feeds
                .get(&id)
                .is_some_and(|feed| Arc::ptr_eq(&feed.latest, &into))
            {
                held.feeds.remove(&id);
            }
            Ok(())
        });
        Feed { token, latest }
    }

    fn tick(&self, ctx: &Ctx, window: String, token: CancellationToken) {
        let events = ctx.events().clone();
        let held = self.held.clone();
        self.ctx.spawn("docker stats tick", async move {
            let mut every = interval_at(deadline(EMIT_EVERY), EMIT_EVERY);
            loop {
                tokio::select! {
                    () = token.cancelled() => return Ok(()),
                    _ = every.tick() => {}
                }
                let samples = samples_of(&lock(&held), &window);
                if !samples.is_empty() {
                    events.emit_to(&window, DOCKER_STATS, StatsEvent { samples });
                }
            }
        });
    }
}

fn drop_window(held: &mut Subscriptions, window: &str) {
    if let Some(open) = held.windows.remove(window) {
        open.token.cancel();
    }
}

fn samples_of(held: &Subscriptions, window: &str) -> Vec<StatsSample> {
    let Some(open) = held.windows.get(window) else {
        return Vec::new();
    };
    let latest = open.ids.iter().filter_map(|id| held.feeds.get(id));
    latest
        .filter_map(|feed| lock(&feed.latest).clone())
        .collect()
}

async fn follow(engine: &Engine, id: &str, into: &Latest) -> Result<(), EngineError> {
    let client = engine.client().await?;
    let path = format!("/containers/{}/stats?stream=1", escape(id, false)?);
    let mut body = client.stream(&path).await?;
    let mut lines = Lines::new(MAX_LINE);
    while let Some(frame) = body.frame().await {
        let Ok(data) = frame.map_err(EngineError::transport)?.into_data() else {
            continue;
        };
        lines.write(&data, |line, _| {
            let message = serde_json::from_slice(line).ok();
            if let Some(found) = message.and_then(|message| sample(id, message)) {
                *lock(into) = Some(found);
            }
        });
    }
    Ok(())
}
