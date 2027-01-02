//! Starts the data program: on the backend's start and again after each restart, it sends
//! `DoorLife.Start` with the home, the storage key and the prompt texts.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use kira_backend::relay::{Policy, Relay};
use kira_backend::{StartError, StartOptions};
use kira_base::sync::lock;
use kira_service::{BoxFuture, Ctx, Doors, Loss, Registry, Service, ServiceError, Upstream};
use kira_svc_secrets::{Secrets, unread_status};
use kira_wire::Secret;
use kira_wire::door::{LifeStart, StoreStatus, Texts};
use kira_wire::door_in::DOOR_LIFE_START;
use tokio_util::sync::CancellationToken;

/// Starts the data program at `program`, of this `version`, behind a relay that starts it again
/// when it dies. `doors` answers its calls. Nothing asks it to exit, so every end but ours is a
/// crash.
pub fn data_program(
    program: PathBuf,
    version: String,
    doors: &Doors,
) -> Result<Upstream, StartError> {
    let doors = doors.clone();
    let start = move || {
        let mut options = StartOptions::new(program.clone(), version.clone());
        options.doors = Some(Arc::new(doors.clone()));
        kira_backend::start(options)
    };
    let first = start()?;
    let exiting = Arc::new(AtomicBool::new(false));
    let relay = Relay::new(first, exiting, Policy::default(), start)?;
    Ok(Upstream::new(Arc::new(relay)))
}

pub(crate) struct DataProgram {
    home: String,
    secrets: Arc<Secrets>,
    /// The start that runs; only the newest program gets one.
    starting: Mutex<Option<CancellationToken>>,
}

impl DataProgram {
    pub(crate) fn new(home: &Path, secrets: Arc<Secrets>) -> Arc<Self> {
        Arc::new(Self {
            home: home.to_string_lossy().into_owned(),
            secrets,
            starting: Mutex::default(),
        })
    }

    fn cancel(&self) {
        if let Some(before) = lock(&self.starting).take() {
            before.cancel();
        }
    }

    /// Never awaited: the key's place may wait on a person, and the backend serves meanwhile.
    fn begin(self: &Arc<Self>, ctx: &Ctx) {
        let (ctx, token) = ctx.detached().cancellable();
        if let Some(before) = lock(&self.starting).replace(token) {
            before.cancel();
        }
        let program = self.clone();
        ctx.clone()
            .spawn("data program start", async move { program.send(ctx).await });
    }

    /// A start that fails is not repeated: later calls get the program's own answer.
    async fn send(&self, ctx: Ctx) -> Result<(), ServiceError> {
        // A store that cannot be read still starts the program, which then works without secrets.
        let read = async {
            let status = self.secrets.status(&ctx).await?;
            Ok::<_, ServiceError>((status, self.secrets.wire_key(&ctx).await?))
        };
        let (status, key) = read.await.unwrap_or_else(|error| {
            tracing::warn!(scope = "program", code = error.code, "storage key not read");
            (unread_status(), Secret::default())
        });
        if ctx.is_cancelled() {
            return Ok(());
        }
        let start = LifeStart {
            home: self.home.clone(),
            key,
            // The built-in texts, until the registry of texts is served here.
            texts: Texts::default(),
            store: StoreStatus {
                available: status.available,
                backend: status.backend,
                insecure_fallback: status.insecure_fallback,
                reason: status.reason,
            },
        };
        match ctx.door(DOOR_LIFE_START, start).await {
            Ok(_) => Ok(()),
            // Only the code: the text may quote what was sent.
            Err(error) if !ctx.is_cancelled() => {
                tracing::error!(
                    scope = "program",
                    code = error.code,
                    "the data program did not start"
                );
                Ok(())
            }
            Err(_) => Ok(()),
        }
    }
}

impl Service for DataProgram {
    fn name(&self) -> &'static str {
        "DataProgram"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.program_lost(|program: Arc<Self>, ctx, loss| async move {
            match loss {
                Loss::Restarted => program.begin(&ctx),
                Loss::GaveUp => program.cancel(),
            }
        });
    }

    fn start(self: Arc<Self>, ctx: Ctx) -> BoxFuture<'static, Result<(), ServiceError>> {
        Box::pin(async move {
            self.begin(&ctx);
            Ok(())
        })
    }

    fn stop(self: Arc<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move { self.cancel() })
    }
}
