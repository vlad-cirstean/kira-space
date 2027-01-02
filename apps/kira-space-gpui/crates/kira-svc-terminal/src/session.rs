//! One open terminal: its backend, why it was closed, and the order in which it ends.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use bytes::Bytes;
use futures_util::future::BoxFuture;
use kira_base::clock::deadline;
use kira_process::roots::Roots;
use rustix::process::Pid;
use tokio::sync::OnceCell;
use tokio::time::timeout_at;
use tokio_util::sync::CancellationToken;

use crate::args::Kind;
use crate::backend::{Backend, CloseCause, Exit, OnData, Size, Timings};

/// Told the exit code and the cause before the exit is sent. Not called for a detached child.
pub type OnEnd = Box<dyn FnOnce(i64, CloseCause) + Send>;

/// Sends the last output with the exit, and resolves once it is sent.
pub type Finish = Box<dyn FnOnce(Exit) -> BoxFuture<'static, ()> + Send>;

/// Pumps the output, then ends the terminal. The caller must drive it: nothing is read and no
/// close finishes otherwise.
pub type End = BoxFuture<'static, ()>;

pub struct Open {
    pub kind: Kind,
    /// The start folder.
    pub cwd: PathBuf,
    /// The child's tree counts as a root of these while the terminal lives.
    pub track: Option<&'static Roots>,
    pub on_data: OnData,
    pub on_end: Option<OnEnd>,
    pub finish: Finish,
}

pub struct Session {
    id: String,
    kind: Kind,
    cwd: PathBuf,
    backend: Arc<dyn Backend>,
    timings: Timings,
    cause: OnceLock<CloseCause>,
    closing: CancellationToken,
    stopped: OnceCell<()>,
    /// The child ended and its output is read.
    over: CancellationToken,
    done: CancellationToken,
}

impl Session {
    pub(crate) fn new(
        id: &str,
        kind: Kind,
        cwd: PathBuf,
        backend: Arc<dyn Backend>,
        timings: Timings,
    ) -> Self {
        Self {
            id: id.to_owned(),
            kind,
            cwd,
            backend,
            timings,
            cause: OnceLock::new(),
            closing: CancellationToken::new(),
            stopped: OnceCell::new(),
            over: CancellationToken::new(),
            done: CancellationToken::new(),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The start folder.
    pub fn cwd(&self) -> &PathBuf {
        &self.cwd
    }

    pub fn pid(&self) -> Option<Pid> {
        self.backend.pid()
    }

    /// The child's current folder, the start folder when the backend cannot tell.
    pub async fn folder(&self) -> PathBuf {
        let folder = self.backend.folder().await;
        folder.unwrap_or_else(|| self.cwd.clone())
    }

    /// Nothing once closed or ended: a keystroke can race either.
    pub async fn write(&self, data: Bytes) -> io::Result<()> {
        if self.closing.is_cancelled() || self.over.is_cancelled() {
            return Ok(());
        }
        let written = tokio::select! {
            biased;
            () = self.closing.cancelled() => return Ok(()),
            written = self.backend.write(data) => written,
        };
        match written {
            Err(_) if self.over.is_cancelled() => Ok(()),
            written => written,
        }
    }

    pub async fn resize(&self, size: Size) -> io::Result<()> {
        if self.closing.is_cancelled() || self.over.is_cancelled() {
            return Ok(());
        }
        self.backend.resize(size).await
    }

    /// Takes no more input from this call on, ahead of [`Session::close`].
    pub(crate) fn doom(&self, cause: CloseCause) -> CloseCause {
        let cause = *self.cause.get_or_init(|| cause);
        self.closing.cancel();
        cause
    }

    pub(crate) fn is_closing(&self) -> bool {
        self.closing.is_cancelled()
    }

    /// Stops the child and waits for the terminal to end. The first closer's cause stands.
    pub async fn close(&self, cause: CloseCause) {
        if !self.over.is_cancelled() {
            let cause = self.doom(cause);
            self.stopped.get_or_init(|| self.backend.stop(cause)).await;
        }
        // Bounded: a backend that gave up must not hang its closer.
        timeout_at(deadline(self.timings.kill_wait), self.done.cancelled())
            .await
            .ok();
    }

    /// The order of the end: exit kept, end hook, last output with exit, then `forget`, then done.
    pub(crate) fn end(
        self: Arc<Self>,
        pump: BoxFuture<'static, Exit>,
        on_end: Option<OnEnd>,
        finish: Finish,
        forget: impl FnOnce() + Send + 'static,
    ) -> End {
        Box::pin(async move {
            let exit = pump.await;
            self.over.cancel();
            if let Some(on_end) = on_end
                && exit != Exit::Detached
            {
                let cause = self.cause.get().copied().unwrap_or_default();
                on_end(exit.code(), cause);
            }
            finish(exit).await;
            forget();
            self.done.cancel();
        })
    }
}
