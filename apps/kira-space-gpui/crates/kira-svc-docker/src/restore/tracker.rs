//! Records each engine's running set and notices an engine restart, with no window open.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::clock::SystemClock;
use kira_base::sync::lock;
use kira_files::watch::Debouncer;
use kira_process::probe;
use kira_service::Ctx;
use kira_svc_store::Db;
use kira_wire::channels::DOCKER_RESTORE;
use kira_wire::docker::RestoreState;
use serde::Deserialize;
use tokio::sync::Notify;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use super::store::Store;
use super::{
    Observation, Observed, PRUNE_AFTER, Snapshot, Timing, build_state, excluded_origin, reconcile,
};
use crate::engine::{Client, Engine, EngineError, escape};
use crate::origin::{COMPOSE_DEPENDS_ON, COMPOSE_PROJECT, COMPOSE_SERVICE, origin_of};
use crate::raw::{self, ContainerRow, Inspect};
use crate::resources::{container_rows, trim_name};

const CALL_TIMEOUT: Duration = Duration::from_secs(15);
const KICK_QUIET: Duration = Duration::from_millis(500);
/// Failures in a row before a fallback client is dropped.
const RESOLVE_AFTER: u32 = 3;

/// The id and creation time (milliseconds) of what the engine makes anew when it starts; an empty
/// id when it has none.
pub type BootProbe = Arc<
    dyn Fn(Arc<Client>) -> BoxFuture<'static, Result<(String, i64), EngineError>> + Send + Sync,
>;

/// Whether a window watches the engine, which keeps a remote one tracked.
pub type Watched = Box<dyn Fn() -> bool + Send + Sync>;

/// Restart policy and `--rm` of a container; none when its inspect failed.
type Settings = Option<(String, bool)>;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Bridge {
    id: String,
    created: String,
}

/// The default bridge network, which a starting engine creates anew.
pub fn bridge_probe() -> BootProbe {
    Arc::new(|client| {
        Box::pin(async move {
            match client.get_json("/networks/bridge").await {
                Ok(answer) => {
                    let bridge: Bridge = raw::whole(answer)?;
                    let at = kira_base::time::iso_or_zero(&bridge.created);
                    Ok((bridge.id, at))
                }
                Err(error) if error.is_not_found() => Ok((String::new(), 0)),
                Err(error) => Err(error),
            }
        })
    })
}

#[derive(Default)]
pub(super) struct Cache {
    /// By engine id; the database is read on first sight only.
    pub(super) snapshots: HashMap<String, Snapshot>,
    /// The last state seen per engine.
    published: HashMap<String, RestoreState>,
    /// The engine of the last publish: a switch always emits.
    last_engine: String,
    /// Container id to the failure of its last restore.
    pub(super) errors: HashMap<String, String>,
    unreachable_since: i64,
    failures: u32,
    pub(super) reachable: bool,
    pub(super) current: RestoreState,
    pub(super) observed: Observation,
}

pub struct Tracker {
    pub(super) ctx: Ctx,
    pub(super) engine: Arc<Engine>,
    pub(super) store: Store,
    pub(super) timing: Timing,
    probe: BootProbe,
    watched: Watched,
    kicks: Debouncer,
    fired: Arc<Notify>,
    stop: CancellationToken,
    /// One observation at a time.
    pub(super) ticking: tokio::sync::Mutex<()>,
    pub(super) cache: Mutex<Cache>,
    /// By id of each live container that was inspected.
    inspected: probe::Cache<Settings>,
}

pub(super) fn no_restore() -> RestoreState {
    RestoreState {
        state: "none".to_owned(),
        ..RestoreState::default()
    }
}

impl Tracker {
    pub fn new(
        ctx: &Ctx,
        engine: Arc<Engine>,
        db: Db,
        timing: Timing,
        probe: BootProbe,
        watched: Watched,
    ) -> Arc<Self> {
        let (ctx, stop) = ctx.cancellable();
        let fired: Arc<Notify> = Arc::default();
        let quiet = KICK_QUIET.min(timing.tick);
        let told = fired.clone();
        let (kicks, debounced) = Debouncer::new(quiet, quiet, move || {
            told.notify_one();
            std::future::ready(())
        });
        let stopped = stop.clone();
        ctx.spawn("docker restore kicks", async move {
            tokio::select! {
                () = stopped.cancelled() => {}
                () = debounced => {}
            }
            Ok(())
        });
        Arc::new(Self {
            ctx,
            engine,
            store: Store::new(db),
            timing,
            probe,
            watched,
            kicks,
            fired,
            stop,
            ticking: tokio::sync::Mutex::new(()),
            cache: Mutex::new(Cache {
                current: no_restore(),
                ..Cache::default()
            }),
            // An answer holds while its container is listed; a failed one is asked again.
            inspected: probe::Cache::new(Arc::new(SystemClock), |found: &Settings| {
                if found.is_some() {
                    Duration::MAX
                } else {
                    Duration::ZERO
                }
            }),
        })
    }

    pub(super) fn now(&self) -> i64 {
        self.ctx.clock().now().timestamp().as_millisecond()
    }

    /// Prunes, observes once, then observes on every tick and kick until [`Self::stop`].
    pub fn start(self: &Arc<Self>) {
        let this = self.clone();
        self.ctx.spawn("docker restore", async move {
            let stop = this.stop.clone();
            tokio::select! {
                () = stop.cancelled() => {}
                () = this.run() => {}
            }
            Ok(())
        });
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    /// Observes soon: something changed.
    pub fn kick(&self) {
        self.kicks.schedule();
    }

    /// The engine was switched: an outage of the one before says nothing about this one.
    pub fn context_changed(&self) {
        lock(&self.cache).unreachable_since = 0;
        self.kick();
    }

    async fn run(&self) {
        let keep = i64::try_from(PRUNE_AFTER.as_millis()).unwrap_or(i64::MAX);
        if let Err(error) = self.store.prune(&self.ctx, self.now() - keep).await {
            tracing::warn!(scope = "docker", error = %error.message, "prune docker restore snapshots");
        }
        loop {
            // An ssh engine would hold a session open all day for nobody.
            if !self.engine.remote().await || (self.watched)() {
                self.tick().await;
            }
            let wait = if lock(&self.cache).reachable {
                self.timing.tick
            } else {
                self.timing.tick * 2
            };
            tokio::select! {
                () = sleep(wait) => {}
                () = self.fired.notified() => {}
            }
        }
    }

    fn mark_down(&self) {
        let now = self.now();
        let retry = {
            let mut cache = lock(&self.cache);
            cache.reachable = false;
            if cache.unreachable_since == 0 {
                cache.unreachable_since = now;
            }
            cache.failures += 1;
            let retry = cache.failures >= RESOLVE_AFTER;
            if retry {
                cache.failures = 0;
            }
            retry
        };
        if retry {
            self.engine.drop_fallback();
        }
    }

    /// Observes the engine once and folds the result into its snapshot; an engine that does not
    /// answer changes nothing.
    pub async fn tick(&self) {
        let _one = self.ticking.lock().await;
        let observed = timeout(CALL_TIMEOUT, self.observe()).await;
        let Ok(Ok((previous, observation))) = observed else {
            self.mark_down();
            return;
        };
        let now = self.now();
        let (next, mut changed) = reconcile(previous.as_ref(), &observation, now, self.timing);
        if changed || previous.is_none() {
            changed = self.save(next.clone()).await;
        }
        {
            let mut cache = lock(&self.cache);
            cache.reachable = true;
            cache.unreachable_since = 0;
            cache.failures = 0;
            if changed {
                cache
                    .snapshots
                    .insert(observation.engine_id.clone(), next.clone());
            }
        }
        self.publish(&next, observation, now);
    }

    /// False keeps the cache on the old snapshot, so that the next tick tries again.
    pub(super) async fn save(&self, next: Snapshot) -> bool {
        match self.store.save(&self.ctx, next).await {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(scope = "docker", error = %error.message, "save docker restore snapshot");
                false
            }
        }
    }

    pub(super) fn publish(&self, snapshot: &Snapshot, observation: Observation, now: i64) {
        let emit = {
            let mut cache = lock(&self.cache);
            let mut state = build_state(Some(snapshot), &observation, now, self.timing);
            for item in &mut state.items {
                item.error = cache.errors.get(&item.id).cloned().unwrap_or_default();
            }
            let engine = observation.engine_id.clone();
            let mut emit = match cache.published.get(&engine) {
                Some(last) => *last != state,
                None => state.state == "pending",
            };
            emit |= !cache.last_engine.is_empty() && cache.last_engine != engine;
            cache.last_engine.clone_from(&engine);
            cache.published.insert(engine, state.clone());
            cache.current = state.clone();
            cache.observed = observation;
            emit.then_some(state)
        };
        if let Some(state) = emit {
            self.ctx.events().emit(DOCKER_RESTORE, state);
        }
    }

    async fn snapshot(&self, engine_id: &str) -> Option<Snapshot> {
        if let Some(known) = lock(&self.cache).snapshots.get(engine_id) {
            return Some(known.clone());
        }
        match self.store.load(&self.ctx, engine_id.to_owned()).await {
            Ok(Some(found)) => {
                lock(&self.cache)
                    .snapshots
                    .insert(engine_id.to_owned(), found.clone());
                Some(found)
            }
            Ok(None) => None,
            Err(error) => {
                tracing::warn!(scope = "docker", error = %error.message, "load docker restore snapshot");
                None
            }
        }
    }

    async fn observe(&self) -> Result<(Option<Snapshot>, Observation), EngineError> {
        let client = self.engine.client().await?;
        client.ping().await?;
        let info = client.get_json("/info").await?;
        let engine_id = info
            .get("ID")
            .and_then(|id| id.as_str())
            .filter(|id| !id.is_empty())
            .ok_or_else(|| EngineError::transport(std::io::Error::other("engine has no id")))?
            .to_owned();
        let (boot_id, boot_at) = (self.probe)(client.clone()).await?;
        let rows = container_rows(&client, true).await?;
        let previous = self.snapshot(&engine_id).await;
        let endpoint = client.endpoint();
        let mut observation = Observation {
            engine_id,
            context: endpoint.context.clone(),
            host: endpoint.host.clone(),
            boot_id,
            boot_at,
            containers: Vec::new(),
            unreachable_since: lock(&self.cache).unreachable_since,
        };
        observation.containers = self
            .containers(&client, rows, previous.as_ref(), &observation)
            .await;
        Ok((previous, observation))
    }

    /// The listed containers, inspecting only for what a list lacks: restart policy and `--rm`
    /// before a first snapshot, `FinishedAt` after an outage of an engine without a bridge.
    async fn containers(
        &self,
        client: &Client,
        rows: Vec<ContainerRow>,
        previous: Option<&Snapshot>,
        observation: &Observation,
    ) -> Vec<Observed> {
        let outage = previous.is_some_and(|p| {
            p.boot_id.is_empty()
                && observation.boot_id.is_empty()
                && observation.unreachable_since > 0
        });
        let known: HashMap<&str, &str> = previous
            .into_iter()
            .flat_map(|p| &p.entries)
            .map(|e| (e.id.as_str(), e.restart_policy.as_str()))
            .collect();
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let name = trim_name(&row.names);
            let label = |key: &str| row.labels.get(key).cloned().unwrap_or_default();
            let (origin, _) = origin_of(&row.labels, &name);
            let mut seen = Observed {
                running: matches!(row.state.as_str(), "running" | "restarting" | "paused"),
                excluded: excluded_origin(origin),
                project: label(COMPOSE_PROJECT),
                service: label(COMPOSE_SERVICE),
                depends_on: label(COMPOSE_DEPENDS_ON),
                image: row.image.clone(),
                id: row.id.clone(),
                name,
                ..Observed::default()
            };
            let policy = known.get(row.id.as_str());
            if let Some(policy) = policy {
                (*policy).clone_into(&mut seen.policy);
            }
            if seen.running && !seen.excluded && policy.is_none() {
                match self.settings(client, &seen.id).await {
                    Some((policy, auto_remove)) => {
                        seen.policy = policy;
                        seen.auto_remove = auto_remove;
                    }
                    // Looked at again on the next tick.
                    None => seen.excluded = true,
                }
            } else if !seen.running && policy.is_some() && outage {
                seen.finished_at = finished_at(client, &seen.id).await;
            }
            out.push(seen);
        }
        let listed: HashSet<&str> = out.iter().map(|c| c.id.as_str()).collect();
        let mut gone = self.inspected.keys(|_| true);
        gone.retain(|id| !listed.contains(id.as_str()));
        self.inspected
            .forget(&gone.iter().map(String::as_str).collect::<Vec<_>>());
        out
    }

    async fn settings(&self, client: &Client, id: &str) -> Settings {
        let asked = || async {
            let host = inspect(client, id).await?.host_config?;
            Some((host.restart_policy.name, host.auto_remove))
        };
        self.inspected.get(&self.stop, id, asked).await
    }
}

async fn inspect(client: &Client, id: &str) -> Option<Inspect> {
    let id = escape(id, false).ok()?;
    let answer = client.get_json(&format!("/containers/{id}/json")).await;
    raw::read(answer.ok()?)
}

/// 0 when unknown.
async fn finished_at(client: &Client, id: &str) -> i64 {
    let state = inspect(client, id).await.and_then(|found| found.state);
    state.map_or(0, |state| kira_base::time::iso_or_zero(&state.finished_at))
}
