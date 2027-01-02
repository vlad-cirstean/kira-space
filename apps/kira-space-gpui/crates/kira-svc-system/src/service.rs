//! The services: the keep-awake button, the figures of the title bar and the two doors of the
//! program that holds the block.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use kira_base::clock::Clock;
use kira_base::sync::lock;
use kira_process::roots::{AGENTS, SCRIPTS, Tracked};
use kira_service::{Ctx, Registry, Service, ServiceError, codes};
use kira_wire::bridge::{
    KEEP_AWAKE_SERVICE_SET_MANUAL, KEEP_AWAKE_SERVICE_STATUS, KeepAwakeStatus,
};
use kira_wire::channels::{APP_METRICS, KEEP_AWAKE_CHANGED};
use kira_wire::door::{AuthOutcome, Authorization, AuthorizeArgs, Process};
use kira_wire::door_out::{DOOR_AUTH_AUTHORIZE, DOOR_PROCESSES_TRACK};
use kira_wire::model::Settings;
use rustix::process::Pid;
use tokio::sync::watch;
use tokio::time::{MissedTickBehavior, interval};

use crate::keep_awake::{Controller, Driver, Reason, Spawn};
use crate::local_auth::{Authorizer, OsAuth, Outcome};
use crate::metrics::{self, Sampler};

/// Builds the hold of a system; [`crate::keep_awake::platform_driver`] in the app.
pub type MakeDriver = Arc<dyn Fn(Spawn) -> Box<dyn Driver> + Send + Sync>;

/// The pause between two figures.
const TICK: Duration = Duration::from_secs(5);

/// Executables counted as the app wherever their parent is: a runner that outlived it.
const APP_NAME: &str = "Kira Space";

struct Held {
    controller: Arc<Controller>,
    ctx: Ctx,
}

/// The running agents, and the setting that says whether they keep the machine awake.
pub struct Agents {
    /// Counts up at each agent that starts or ends.
    pub changes: watch::Receiver<u64>,
    pub settings: watch::Receiver<Arc<Settings>>,
    pub count: Arc<dyn Fn() -> usize + Send + Sync>,
}

impl Agents {
    /// Holds the machine while the setting is on and an agent runs.
    async fn follow(mut self, ctx: Ctx, controller: Arc<Controller>) -> Result<(), ServiceError> {
        let mut held = false;
        loop {
            let enabled = self
                .settings
                .borrow_and_update()
                .agent
                .keep_awake_with_agents;
            self.changes.borrow_and_update();
            let on = enabled && (self.count)() > 0;
            if on != held {
                held = on;
                controller.set(Reason::Agent, on).await;
                ctx.events().emit(KEEP_AWAKE_CHANGED, controller.status());
            }
            let moved = tokio::select! {
                () = ctx.cancelled() => return Ok(()),
                moved = self.changes.changed() => moved,
                moved = self.settings.changed() => moved,
            };
            // Nothing is left to follow once a source is gone.
            if moved.is_err() {
                return Ok(());
            }
        }
    }
}

pub struct KeepAwakeService {
    driver: MakeDriver,
    /// Taken by `start`.
    agents: Mutex<Option<Agents>>,
    /// Set by `start`: the driver's tasks belong to the service.
    held: OnceLock<Held>,
}

impl KeepAwakeService {
    pub fn new(driver: MakeDriver, agents: Agents) -> Arc<Self> {
        Arc::new(Self {
            driver,
            agents: Mutex::new(Some(agents)),
            held: OnceLock::new(),
        })
    }

    /// Takes the hold again: it may not have survived the sleep.
    pub fn system_woke(&self) {
        if let Some(Held { controller, ctx }) = self.held.get() {
            let controller = controller.clone();
            ctx.spawn("keep awake after wake", async move {
                controller.rearm().await;
                Ok(())
            });
        }
    }

    fn held(&self) -> Result<&Held, ServiceError> {
        self.held
            .get()
            .ok_or_else(|| ServiceError::new(codes::UNAVAILABLE, "keep awake has not started"))
    }
}

impl Service for KeepAwakeService {
    fn name(&self) -> &'static str {
        "keep awake"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            KEEP_AWAKE_SERVICE_STATUS,
            |service: Arc<Self>, _, _| async move { Ok(service.held()?.controller.status()) },
        );
        to.method(
            KEEP_AWAKE_SERVICE_SET_MANUAL,
            |service: Arc<Self>, ctx: Ctx, (args,)| async move {
                let controller = &service.held()?.controller;
                controller.set(Reason::Manual, args.enabled).await;
                let status: KeepAwakeStatus = controller.status();
                ctx.events().emit(KEEP_AWAKE_CHANGED, status.clone());
                Ok(status)
            },
        );
    }

    fn start(
        self: Arc<Self>,
        ctx: Ctx,
    ) -> futures_util::future::BoxFuture<'static, Result<(), ServiceError>> {
        let tasks = ctx.clone();
        let spawn: Spawn = Arc::new(move |work| {
            tasks.spawn("keep awake", async move {
                work.await;
                Ok(())
            });
        });
        let controller = Arc::new(Controller::new((self.driver)(spawn)));
        if let Some(agents) = lock(&self.agents).take() {
            let follow = agents.follow(ctx.clone(), controller.clone());
            ctx.spawn("keep awake with agents", follow);
        }
        // `start` runs once.
        self.held.set(Held { controller, ctx }).ok();
        Box::pin(async { Ok(()) })
    }

    fn stop(self: Arc<Self>) -> futures_util::future::BoxFuture<'static, ()> {
        Box::pin(async move {
            if let Some(held) = self.held.get() {
                held.controller.close().await;
            }
        })
    }
}

/// Emits the figures, and counts the block's children among them.
pub struct FiguresService {
    sampler: Arc<Mutex<Sampler>>,
    tracked: Mutex<HashMap<i32, Tracked<'static>>>,
}

impl FiguresService {
    pub fn new(clock: Arc<dyn Clock>) -> Arc<Self> {
        let sampler = Sampler::new(
            Box::new(metrics::System),
            clock,
            std::process::id().cast_signed(),
            vec![APP_NAME.to_owned()],
        );
        Arc::new(Self {
            sampler: Arc::new(Mutex::new(sampler)),
            tracked: Mutex::default(),
        })
    }

    fn track(&self, process: &Process) {
        let Ok(id) = i32::try_from(process.pid) else {
            return;
        };
        let mut tracked = lock(&self.tracked);
        tracked.remove(&id);
        if process.alive
            && let Some(pid) = Pid::from_raw(id)
        {
            tracked.insert(id, SCRIPTS.track(pid));
        }
    }

    async fn tick(self: Arc<Self>, ctx: Ctx) -> Result<(), ServiceError> {
        let mut ticks = interval(TICK);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        // The first reading has no CPU figure: it is what the next one is measured from.
        let mut first = true;
        loop {
            tokio::select! {
                () = ctx.cancelled() => return Ok(()),
                _ = ticks.tick() => {}
            }
            let sampler = self.sampler.clone();
            let sample = ctx
                .blocking(move || {
                    let pids = |roots: &kira_process::roots::Roots| -> Vec<i32> {
                        roots
                            .pids()
                            .iter()
                            .map(|p| p.as_raw_nonzero().get())
                            .collect()
                    };
                    lock(&sampler).sample(&pids(&AGENTS), &pids(&SCRIPTS))
                })
                .await?;
            match sample {
                Ok(sample) if !first => ctx.events().emit(APP_METRICS, sample),
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(scope = "metrics", error = %error, "sample failed");
                }
            }
            first = false;
        }
    }
}

impl Service for FiguresService {
    fn name(&self) -> &'static str {
        "figures"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.door_channel(
            DOOR_PROCESSES_TRACK,
            |service: Arc<Self>, _, process| async move {
                service.track(&process);
                Ok(())
            },
        );
    }

    fn start(
        self: Arc<Self>,
        ctx: Ctx,
    ) -> futures_util::future::BoxFuture<'static, Result<(), ServiceError>> {
        ctx.clone().spawn("figures", self.tick(ctx));
        Box::pin(async { Ok(()) })
    }
}

/// Answers the block's consent door with the one authorizer, so that a grant spans the whole app.
pub struct ConsentService {
    authorizer: Arc<Authorizer>,
}

impl ConsentService {
    pub fn new(clock: Arc<dyn Clock>, system: Arc<dyn OsAuth>) -> Arc<Self> {
        Arc::new(Self {
            authorizer: Arc::new(Authorizer::new(clock, system)),
        })
    }

    async fn authorize(
        &self,
        ctx: &Ctx,
        asked: AuthorizeArgs,
    ) -> Result<Authorization, ServiceError> {
        let authorizer = self.authorizer.clone();
        let outcome = ctx
            .blocking(move || authorizer.authorize(&asked.reason, asked.confirmed))
            .await?
            .map_err(|error| ServiceError::new(codes::INTERNAL, error.to_string()))?;
        Ok(Authorization {
            outcome: match outcome {
                Outcome::Granted => AuthOutcome::GRANTED,
                Outcome::Cancelled => AuthOutcome::CANCELLED,
                Outcome::Unavailable => AuthOutcome::UNAVAILABLE,
            },
        })
    }
}

impl Service for ConsentService {
    fn name(&self) -> &'static str {
        "consent"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.door(
            DOOR_AUTH_AUTHORIZE,
            |service: Arc<Self>, ctx, asked| async move { service.authorize(&ctx, asked).await },
        );
    }
}
