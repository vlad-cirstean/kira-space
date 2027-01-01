//! What a window asks of restore: the state, a restore and a dismissal.

use std::collections::HashSet;
use std::sync::Arc;

use kira_base::sync::lock;
use kira_messages::messages::catalog::backend::CORE_DOCKER_RESTORE_NOT_PENDING_BODY;
use kira_messages::text::backend::CoreDockerRestoreNotRestorableBody;
use kira_service::{ServiceError, codes};
use kira_wire::docker::{RestoreArgs, RestoreResult, RestoreResultItem, RestoreState};
use tokio::sync::oneshot;

use super::tracker::{Tracker, no_restore};
use super::{
    Entry, HEALTH_WAIT, Snapshot, Tracking, build_state, order, rebuild_tracking, wait_dependencies,
};
use crate::actions;

fn not_pending() -> ServiceError {
    ServiceError::text(codes::CONFLICT, CORE_DOCKER_RESTORE_NOT_PENDING_BODY.text())
}

impl Tracker {
    /// Observes, then gives the current engine's state; "none" for an engine that does not answer.
    pub async fn state_now(&self) -> RestoreState {
        self.tick().await;
        self.current()
    }

    /// The last published state, without asking the engine.
    pub fn current(&self) -> RestoreState {
        let cache = lock(&self.cache);
        if cache.reachable {
            cache.current.clone()
        } else {
            no_restore()
        }
    }

    fn pending(&self, engine_id: &str) -> Result<Snapshot, ServiceError> {
        let cache = lock(&self.cache);
        let current = &cache.observed.engine_id;
        cache
            .snapshots
            .get(current)
            .filter(|s| cache.reachable && current == engine_id && s.state == Tracking::Pending)
            .cloned()
            .ok_or_else(not_pending)
    }

    /// Starts the picked containers in dependency order. A caller that leaves does not stop it half
    /// way.
    pub async fn restore(
        self: &Arc<Self>,
        args: RestoreArgs,
    ) -> Result<RestoreResult, ServiceError> {
        let this = self.clone();
        let (done, result) = oneshot::channel();
        self.ctx
            .detached()
            .spawn("docker restore containers", async move {
                // A caller that left has nothing to get.
                done.send(this.restore_now(args).await).ok();
                Ok(())
            });
        result
            .await
            .map_err(|_| ServiceError::new(codes::INTERNAL, "the restore did not finish"))?
    }

    async fn restore_now(&self, args: RestoreArgs) -> Result<RestoreResult, ServiceError> {
        self.tick().await;
        let snapshot = self.pending(&args.engine_id)?;
        if args.ids.is_empty() {
            return Err(ServiceError::required("ids"));
        }
        let picked = self.picked(&snapshot, &args.ids)?;
        let client = self.engine.for_call().await?;
        let mut items = Vec::with_capacity(picked.len());
        let mut failed = HashSet::new();
        for entry in order(picked) {
            let waited =
                wait_dependencies(&client, &entry, &snapshot.entries, &failed, HEALTH_WAIT);
            let outcome = match waited.await {
                Ok(()) => actions::start(&client, &entry.id)
                    .await
                    .map_err(|error| self.engine.failed(&client, error).message),
                Err(why) => Err(why),
            };
            let error = outcome.err().unwrap_or_default();
            {
                let mut cache = lock(&self.cache);
                if error.is_empty() {
                    cache.errors.remove(&entry.id);
                } else {
                    cache.errors.insert(entry.id.clone(), error.clone());
                    failed.insert(entry.id.clone());
                }
            }
            items.push(RestoreResultItem {
                ok: error.is_empty(),
                id: entry.id,
                name: entry.name,
                error,
            });
        }
        self.tick().await;
        Ok(RestoreResult { items })
    }

    /// The entries of `ids`, each of which must still be open.
    fn picked(&self, snapshot: &Snapshot, ids: &[String]) -> Result<Vec<Entry>, ServiceError> {
        let observed = lock(&self.cache).observed.clone();
        let state = build_state(Some(snapshot), &observed, self.now(), self.timing);
        let open: HashSet<&str> = state
            .items
            .iter()
            .filter(|item| matches!(item.status.as_str(), "restorable" | "waiting"))
            .map(|item| item.id.as_str())
            .collect();
        if let Some(id) = ids.iter().find(|id| !open.contains(id.as_str())) {
            let text = CoreDockerRestoreNotRestorableBody { id };
            return Err(ServiceError::text(codes::BAD_REQUEST, text));
        }
        let picked = snapshot.entries.iter().filter(|e| ids.contains(&e.id));
        Ok(picked.cloned().collect())
    }

    /// Drops the pending restore and tracks the running set again.
    pub async fn dismiss(&self, engine_id: &str) -> Result<(), ServiceError> {
        self.tick().await;
        self.pending(engine_id)?;
        let _one = self.ticking.lock().await;
        let observation = {
            let mut cache = lock(&self.cache);
            cache.errors.clear();
            cache.observed.clone()
        };
        let now = self.now();
        let next = rebuild_tracking(&observation, now);
        if self.save(next.clone()).await {
            lock(&self.cache)
                .snapshots
                .insert(engine_id.to_owned(), next.clone());
        }
        self.publish(&next, observation, now);
        Ok(())
    }
}
