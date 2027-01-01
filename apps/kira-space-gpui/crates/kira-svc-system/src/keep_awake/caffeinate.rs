//! The macOS hold: a `caffeinate` child in its own process group.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_process::locate::look_path;
use kira_process::run::{Group, Kill, Options, Sink, Stdin, own_env, run};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use super::{Driver, Lost};

/// Starts the future that watches a child; the service gives `Ctx::spawn`.
pub type Spawn = Arc<dyn Fn(BoxFuture<'static, ()>) + Send + Sync>;

/// Used when `PATH` does not name it: every macOS ships it here.
const FALLBACK: &str = "/usr/bin/caffeinate";

/// `-i` blocks idle sleep, `-s` system sleep (on power only), `-w` ends the child with this app, so
/// that a crash cannot leave the hold behind.
fn arguments(pid: u32) -> [String; 4] {
    ["-i".into(), "-s".into(), "-w".into(), pid.to_string()]
}

pub struct Caffeinate {
    spawn: Spawn,
    /// Replaces the program in a test; nothing else chooses what is started.
    program: Option<PathBuf>,
    child: Option<CancellationToken>,
}

impl Caffeinate {
    pub fn new(spawn: Spawn) -> Self {
        Self {
            spawn,
            program: None,
            child: None,
        }
    }

    #[cfg(test)]
    pub(super) fn with_program(spawn: Spawn, program: PathBuf) -> Self {
        let mut driver = Self::new(spawn);
        driver.program = Some(program);
        driver
    }

    fn program(&self) -> PathBuf {
        self.program.clone().unwrap_or_else(|| {
            let path = std::env::var_os("PATH");
            look_path("caffeinate", path.as_deref()).unwrap_or_else(|| PathBuf::from(FALLBACK))
        })
    }
}

impl Driver for Caffeinate {
    fn acquire(&mut self, lost: Lost) -> BoxFuture<'_, io::Result<()>> {
        self.release();
        let mut argv: Vec<OsString> = vec![self.program().into_os_string()];
        argv.extend(arguments(std::process::id()).map(OsString::from));
        let token = CancellationToken::new();
        self.child = Some(token.clone());
        let (started, start) = oneshot::channel::<io::Result<()>>();
        // A dropped call leaves nothing held, so its child must end with it.
        let abandoned = token.clone().drop_guard();
        (self.spawn)(Box::pin(watch(argv, token, started, lost)));
        Box::pin(async move {
            let taken = start
                .await
                .unwrap_or_else(|_| Err(io::Error::other("keepawake: caffeinate was not started")));
            if taken.is_ok() {
                abandoned.disarm();
            }
            taken
        })
    }

    fn release(&mut self) {
        if let Some(token) = self.child.take() {
            token.cancel();
        }
    }

    fn supported(&self) -> bool {
        true
    }
}

impl Drop for Caffeinate {
    fn drop(&mut self) {
        self.release();
    }
}

async fn watch(
    argv: Vec<OsString>,
    token: CancellationToken,
    started: oneshot::Sender<io::Result<()>>,
    lost: Lost,
) {
    let started = Arc::new(Mutex::new(Some(started)));
    let on_start = started.clone();
    let exit = run(
        &token,
        &argv,
        Options {
            dir: None,
            env: own_env(),
            group: Group::Group,
            stdin: Stdin::Null,
            stdout: Sink::Null,
            stderr: Sink::Null,
            timeout: None,
            grace: Duration::from_secs(1),
            kill: Kill::Now,
            on_start: Some(Box::new(move |_| {
                if let Some(started) = lock(&on_start).take() {
                    started.send(Ok(())).ok();
                }
                Box::new(())
            })),
        },
    )
    .await;
    if token.is_cancelled() {
        return;
    }
    let unsent = lock(&started).take();
    match (exit, unsent) {
        (Err(error), Some(started)) => {
            let error = io::Error::new(
                error.kind(),
                format!("keepawake: start caffeinate: {error}"),
            );
            started.send(Err(error)).ok();
        }
        (Err(error), None) => lost(format!("keepawake: caffeinate: {error}")),
        (Ok(exit), _) => lost(match exit.signal {
            Some(signal) => format!("keepawake: caffeinate ended by signal {signal}"),
            None => format!("keepawake: caffeinate exited with status {}", exit.code),
        }),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_arguments_are_fixed() {
        assert_eq!(super::arguments(4242), ["-i", "-s", "-w", "4242"]);
    }
}
