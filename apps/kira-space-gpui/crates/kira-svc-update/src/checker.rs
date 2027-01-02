//! One cached answer of the release index. Nothing asks at start; a good answer holds long, a
//! failure is retried sooner, and callers that ask together share one fetch.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use kira_base::sync::lock;
use kira_release::consts::{
    CHECK_FAILURE_INTERVAL, CHECK_OK_INTERVAL, CHECK_TIMEOUT, MAX_INDEX_BYTES,
};
use kira_release::index::parse_index;
use kira_release::step::{Step, next_step};
use kira_release::version::is_release_build;

use kira_service::{Ctx, Flight, ServiceError};

use crate::fetch::{self, Cause};

/// What a check says; versions carry no `v`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) current: String,
    pub(crate) step: Step,
}

impl Found {
    fn of(running: &str) -> Self {
        Self {
            current: running.to_owned(),
            step: Step::default(),
        }
    }
}

#[derive(Default)]
struct Cache {
    checked: Option<Instant>,
    ok: bool,
    found: Step,
}

pub(crate) enum CheckError {
    /// A development build never checks.
    NotRelease,
    Fetch(Cause),
    /// The caller left, or the app is stopping.
    Ended(ServiceError),
}

pub(crate) struct Source {
    pub(crate) running: String,
    pub(crate) agent: String,
    pub(crate) index_url: String,
    /// Empty where no asset fits this machine, so nothing is offered.
    pub(crate) asset: String,
}

pub(crate) struct Checker {
    source: Source,
    cache: Mutex<Cache>,
    flight: Flight<(), Result<Step, Cause>>,
}

impl Checker {
    pub(crate) fn new(source: Source) -> Arc<Self> {
        Arc::new(Self {
            source,
            cache: Mutex::default(),
            flight: Flight::default(),
        })
    }

    /// The cached answer, refreshed when due. A failed check keeps the last one.
    pub(crate) async fn status(self: &Arc<Self>, ctx: &Ctx) -> Found {
        if !is_release_build(&self.source.running) {
            return Found::of(&self.source.running);
        }
        if self.due(ctx.clock().instant()) {
            // The failure is logged where it happens.
            self.fetch(ctx).await.ok();
        }
        self.found(lock(&self.cache).found.clone())
    }

    /// Fetches now, whatever the cache holds.
    pub(crate) async fn check(self: &Arc<Self>, ctx: &Ctx) -> Result<Found, CheckError> {
        if !is_release_build(&self.source.running) {
            return Err(CheckError::NotRelease);
        }
        Ok(self.found(self.fetch(ctx).await?))
    }

    fn found(&self, step: Step) -> Found {
        let running = &self.source.running;
        Found {
            current: running.strip_prefix('v').unwrap_or(running).to_owned(),
            step,
        }
    }

    fn due(&self, now: Instant) -> bool {
        let cache = lock(&self.cache);
        let interval = if cache.ok {
            CHECK_OK_INTERVAL
        } else {
            CHECK_FAILURE_INTERVAL
        };
        cache
            .checked
            .is_none_or(|at| now.saturating_duration_since(at) >= interval)
    }

    async fn fetch(self: &Arc<Self>, ctx: &Ctx) -> Result<Step, CheckError> {
        let checker = self.clone();
        self.flight
            .run(ctx, "update check", (), move |ctx| async move {
                Ok(checker.refresh(&ctx).await)
            })
            .await
            .map_err(CheckError::Ended)?
            .map_err(CheckError::Fetch)
    }

    async fn refresh(&self, ctx: &Ctx) -> Result<Step, Cause> {
        let source = &self.source;
        let releases = fetch::get(
            &source.index_url,
            &source.agent,
            MAX_INDEX_BYTES,
            CHECK_TIMEOUT,
        )
        .await
        .and_then(|body| parse_index(&body).map_err(Cause::Unknown));
        let mut cache = lock(&self.cache);
        cache.checked = Some(ctx.clock().instant());
        cache.ok = releases.is_ok();
        match releases {
            Ok(releases) => {
                cache.found = next_step(&source.running, &releases, &source.asset);
                Ok(cache.found.clone())
            }
            Err(cause) => {
                tracing::debug!(scope = "appupdate", %cause, "check failed");
                Err(cause)
            }
        }
    }
}
