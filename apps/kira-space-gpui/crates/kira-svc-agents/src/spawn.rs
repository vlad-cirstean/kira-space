//! Who runs the child of a headless run: this process, or a runner.

use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_process::lines::LineWriter;
use kira_process::run::{self, Env, Group, Kill, OnStart, Options, Sink, Stdin};
use tokio_util::sync::CancellationToken;

use crate::headless::Handler;

pub use kira_process::run::Exit;

/// A prompt travels in the start message of a runner session, inside its 1 MiB frame limit with
/// the environment beside it. A longer one runs on this machine.
pub const PROMPT_MAX: usize = 512 << 10;

pub type BoxError = Box<dyn Error + Send + Sync>;

#[derive(Debug)]
pub enum SpawnError {
    /// The caller left and the child runs on; a later follow joins it. Not a failure of the run.
    Detached,
    Start(io::Error),
    /// The run failed after its start.
    Failed(BoxError),
}

impl fmt::Display for SpawnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Detached => f.write_str("harness: the child keeps running without this process"),
            Self::Start(error) => error.fmt(f),
            Self::Failed(error) => error.fmt(f),
        }
    }
}

impl Error for SpawnError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Detached => None,
            Self::Start(error) => error.source(),
            Self::Failed(error) => error.source(),
        }
    }
}

/// Where the output of a child goes, and how long it may run.
pub struct ChildIo<'a> {
    pub stdout: &'a mut (dyn FnMut(&[u8]) + Send),
    pub stderr: &'a mut (dyn FnMut(&[u8]) + Send),
    pub timeout: Duration,
    /// From SIGTERM to SIGKILL, and how long output is read after the exit.
    pub grace: Duration,
}

/// One child to run. No `Debug`: `argv` and `env` can carry a secret.
pub struct Child<'a> {
    pub argv: Vec<OsString>,
    /// The whole environment.
    pub env: Env,
    pub dir: Option<PathBuf>,
    pub stdin: Vec<u8>,
    pub io: ChildIo<'a>,
    /// Called with the pid of a local child.
    pub on_start: Option<OnStart<'a>>,
}

pub trait Spawner: Send + Sync {
    fn run<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        child: Child<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>>;
}

/// A child that outlives this process.
pub trait Reattachable: Spawner {
    /// Joins a child an earlier life of this process started and runs it to its end.
    fn follow<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        io: ChildIo<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>>;
}

/// Runs the child as this process's own, in its own session.
pub struct LocalSpawner;

impl Spawner for LocalSpawner {
    fn run<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        child: Child<'a>,
    ) -> BoxFuture<'a, Result<Exit, SpawnError>> {
        Box::pin(async move {
            let Child {
                argv,
                env,
                dir,
                stdin,
                io,
                on_start,
            } = child;
            let started = Arc::new(AtomicBool::new(false));
            let seen = Arc::clone(&started);
            let on_start: OnStart<'_> = Box::new(move |pid| {
                seen.store(true, Ordering::Release);
                match on_start {
                    Some(then) => then(pid),
                    None => Box::new(()),
                }
            });
            let options = Options {
                dir: dir.as_deref(),
                env,
                group: Group::Session,
                stdin: Stdin::Bytes(&stdin),
                stdout: Sink::Each(io.stdout),
                stderr: Sink::Each(io.stderr),
                timeout: Some(io.timeout),
                grace: io.grace,
                kill: Kill::Term,
                on_start: Some(on_start),
            };
            run::run(cancel, &argv, options).await.map_err(|error| {
                if started.load(Ordering::Acquire) {
                    SpawnError::Failed(Box::new(error))
                } else {
                    SpawnError::Start(error)
                }
            })
        })
    }
}

/// A line writer that holds a partial last line until [`FlushWriter::flush`].
pub trait FlushWriter: Send {
    fn write(&mut self, bytes: &[u8]);
    fn flush(&mut self);
}

impl<F: FnMut(String) + Send> FlushWriter for LineWriter<F> {
    fn write(&mut self, bytes: &[u8]) {
        LineWriter::write(self, bytes);
    }

    fn flush(&mut self) {
        LineWriter::flush(self);
    }
}

pub struct Streams {
    pub stdout: Box<dyn FlushWriter>,
    pub stderr: Box<dyn FlushWriter>,
}

/// A provider that reads the raw output of a headless run without running the process, so a
/// followed run reads like a started one. The caller flushes both writers.
pub trait Streamer: Send + Sync {
    fn streams(&self, handler: Arc<dyn Handler>) -> Streams;
}
