//! A fetch, a person's or a timer's, and when the next background one runs.

use std::sync::Arc;
use std::time::Duration;

use kira_base::sync::lock;
use kira_messages::messages::catalog::backend as catalog;
use kira_process::run::Env;
use kira_service::{Ctx, ServiceError, codes};
use kira_wire::configsync::Status;
use kira_wire::door::ANSWER_WAIT;

use crate::mirror::Failure;
use crate::schedule::Outcome;
use crate::service::ConfigSyncService;
use crate::tree::SharedTree;

const FETCH_TIMEOUT: Duration = Duration::from_secs(2 * 60);

/// Who a credential prompt of an explicit fetch names.
const PROMPT_SOURCE: &str = "Shared config";

/// Says no fetch runs, however the one that runs ends.
struct Fetching(Arc<ConfigSyncService>);

impl Drop for Fetching {
    fn drop(&mut self) {
        self.0.loaded().fetching = false;
    }
}

impl ConfigSyncService {
    /// Fetches and counts what a pull would change; prompts go to `window_key`'s window. A failed
    /// fetch is a problem of the status, not an error.
    pub(crate) async fn fetch_now(
        self: &Arc<Self>,
        ctx: &Ctx,
        window_key: String,
    ) -> Result<Status, ServiceError> {
        if self.fetch_once(ctx, Some(window_key)).await?.is_none() {
            let message = catalog::SPACE_CONFIG_SYNC_NOT_CONFIGURED_BODY;
            return Err(ServiceError::new(codes::NOT_FOUND, message.text()));
        }
        self.status(ctx).await
    }

    /// One fetch; `window` is that of a person who asked. `None` with no repository.
    async fn fetch_once(
        self: &Arc<Self>,
        ctx: &Ctx,
        window: Option<String>,
    ) -> Result<Option<Outcome>, ServiceError> {
        let _one = self.fetch.lock().await;
        let repo = self
            .blocking(ctx, |this| {
                let mut inner = this.loaded();
                let repo = inner.settings.repo.clone();
                let branch = inner.settings.branch().to_owned();
                inner.fetching = repo.is_some();
                Ok(repo.map(|repo| (repo.url, branch)))
            })
            .await?;
        let Some((url, branch)) = repo else {
            return Ok(None);
        };
        let fetching = Fetching(self.clone());
        self.emit(ctx).await?;
        let explicit = window.is_some();
        let tree = self.pull(ctx, &url, &branch, window).await;
        let outcome = match &tree {
            Ok(_) => Outcome::Ok,
            Err(failure) if failure.transient => Outcome::Transient,
            Err(_) => Outcome::Permanent,
        };
        let repo_set = self.repo_set(ctx).await?;
        let now = ctx.clock().now().timestamp();
        self.blocking(ctx, move |this| {
            match tree {
                Ok(tree) => this.fetched(&url, &tree, &repo_set, now),
                Err(failure) => this.fetch_failed(failure.problem),
            }
            Ok(())
        })
        .await?;
        drop(fetching);
        self.emit(ctx).await?;
        if explicit && outcome == Outcome::Ok {
            self.rearm(ctx).await?;
        }
        Ok(Some(outcome))
    }

    /// Updates the mirror and reads the branch's tip, within the limit of who asked.
    async fn pull(
        &self,
        ctx: &Ctx,
        url: &str,
        branch: &str,
        window: Option<String>,
    ) -> Result<SharedTree, Failure> {
        let limit = match window {
            Some(_) => ANSWER_WAIT,
            None => FETCH_TIMEOUT,
        };
        let (limited, cancel) = ctx.cancellable();
        // A background fetch gets no askpass and fails at once on a prompt.
        let broker = self.credentials.broker().filter(|b| b.should_interpose(""));
        let mut env = Env::new();
        let _operation = match (window, broker) {
            (Some(window), Some(broker)) => {
                let prompter = self.credentials.relay().prompter(window, PROMPT_SOURCE, "");
                match broker.operation(cancel.clone(), prompter) {
                    Ok(operation) => {
                        env = broker.env();
                        env.extend(operation.env());
                        Some(operation)
                    }
                    Err(error) => {
                        tracing::warn!(scope = "configsync", %error, "set up the git prompt");
                        None
                    }
                }
            }
            _ => None,
        };
        let work = async {
            let commit = self.mirror.fetch(&limited, url, branch, env).await?;
            self.mirror.read_tree(&limited, &commit, url).await
        };
        let mut work = std::pin::pin!(work);
        match tokio::time::timeout(limit, &mut work).await {
            Ok(done) => done,
            Err(_) => {
                cancel.cancel();
                work.await
            }
        }
    }

    /// Schedules the next background fetch after `wait`, in place of a pending one.
    pub(crate) fn arm(&self, wait: Duration) {
        self.timer.send_replace(Some(wait));
    }

    pub(crate) fn disarm(&self) {
        lock(&self.schedule).reset();
        self.timer.send_replace(None);
    }

    /// Restarts the schedule after a fetch a person asked for, clearing a stop and the back-off.
    async fn rearm(self: &Arc<Self>, ctx: &Ctx) -> Result<(), ServiceError> {
        let minutes = self.minutes(ctx).await?;
        lock(&self.schedule).reset();
        if let Some(wait) = minutes
            .and_then(|n| u64::try_from(n).ok())
            .filter(|&n| n > 0)
        {
            self.arm(Duration::from_secs(wait * 60));
        }
        Ok(())
    }

    /// The interval as the settings say it now, with a repository configured.
    async fn minutes(self: &Arc<Self>, ctx: &Ctx) -> Result<Option<i64>, ServiceError> {
        self.blocking(ctx, |this| {
            let inner = this.loaded();
            Ok(inner
                .settings
                .repo
                .as_ref()
                .map(|_| inner.settings.minutes()))
        })
        .await
    }

    /// One background fetch, and the wait before the next; none to stop until a person fetches.
    async fn tick(self: &Arc<Self>, ctx: &Ctx) -> Result<Option<Duration>, ServiceError> {
        if self.minutes(ctx).await?.is_none_or(|minutes| minutes <= 0) {
            return Ok(None);
        }
        let Some(outcome) = self.fetch_once(ctx, None).await? else {
            return Ok(None);
        };
        let Some(minutes) = self.minutes(ctx).await? else {
            return Ok(None);
        };
        Ok(lock(&self.schedule).after(minutes, outcome))
    }

    pub(crate) fn spawn_timer(self: &Arc<Self>, ctx: &Ctx) {
        let (this, ctx_of_task) = (self.clone(), ctx.clone());
        let mut armed = self.timer.subscribe();
        ctx.spawn("configsync-timer", async move {
            let ctx = ctx_of_task;
            let timer = async {
                loop {
                    let wait = *armed.borrow_and_update();
                    let due = async {
                        match wait {
                            Some(wait) => tokio::time::sleep(wait).await,
                            None => std::future::pending().await,
                        }
                    };
                    tokio::select! {
                        changed = armed.changed() => {
                            if changed.is_err() {
                                return;
                            }
                        }
                        () = due => {
                            let next = match this.tick(&ctx).await {
                                Ok(next) => next,
                                Err(error) => {
                                    tracing::warn!(scope = "configsync", code = %error.code, "fetch");
                                    None
                                }
                            };
                            // A change made during the fetch stands.
                            if !armed.has_changed().unwrap_or(false) {
                                this.timer.send_replace(next);
                            }
                        }
                    }
                }
            };
            tokio::select! {
                () = ctx.cancelled() => {}
                () = timer => {}
            }
            Ok(())
        });
    }
}
