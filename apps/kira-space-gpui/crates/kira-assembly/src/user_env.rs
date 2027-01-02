//! The app's one user environment: this process's, plus what the login shell's profile adds, for
//! children that run the user's code. The data program reads it through its door.

use std::sync::Arc;

use kira_process::own_env;
use kira_process::user_env::UserEnv;
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError};
use kira_wire::door::UserEnv as Vars;
use kira_wire::door_out::DOOR_USER_ENV_GET;
use kira_wire::{Empty, Secret};
use tokio_util::sync::CancellationToken;

pub(crate) struct UserEnvService {
    env: Arc<UserEnv>,
    /// Ends the probe, at quit.
    stop: CancellationToken,
}

impl UserEnvService {
    /// `probe` false leaves the process environment as is, plus `SHELL`.
    pub(crate) fn new(probe: bool) -> Arc<Self> {
        let stop = CancellationToken::new();
        let env = Arc::new(UserEnv::new(own_env(), probe, stop.clone()));
        Arc::new(Self { env, stop })
    }

    /// Waits for the probe. The values are secrets: they are in no log and no error.
    async fn door_get(self: Arc<Self>, _: Ctx, _: Empty) -> Result<Vars, ServiceError> {
        let vars = self.env.env().await;
        Ok(Vars {
            vars: vars
                .into_iter()
                .map(|(name, value)| {
                    let entry = [name, value].join(std::ffi::OsStr::new("="));
                    Secret(entry.to_string_lossy().into_owned())
                })
                .collect(),
        })
    }
}

impl Service for UserEnvService {
    fn name(&self) -> &'static str {
        "UserEnv"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.door(DOOR_USER_ENV_GET, Self::door_get);
    }

    /// Probes in the background, so that the first child that needs it waits less.
    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        let env = self.env.clone();
        ctx.spawn("user environment probe", async move {
            env.env().await;
            Ok(())
        });
        Box::pin(async { Ok(()) })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        self.stop.cancel();
        Box::pin(async {})
    }
}
