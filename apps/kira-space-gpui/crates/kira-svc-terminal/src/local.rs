//! A child on a PTY this process owns.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use futures_util::future::BoxFuture;
use kira_base::clock::deadline;
use kira_base::sync::lock;
use kira_process::drain::Drain;
use kira_process::pty::{self, Input, Output, Resizer};
use kira_process::run::{Env, signal_group};
use rustix::process::{Pid, Signal};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::Child;
use tokio::time::timeout_at;
use tokio_util::sync::CancellationToken;

use crate::backend::{Backend, CloseCause, Exit, OnData, Size, Timings};

const READ_BUF: usize = 32 * 1024;

/// How long output is waited for once the child ended: a job that holds the terminal never ends it.
const EXIT_DRAIN: Duration = Duration::from_millis(200);

/// What keeps the terminal open besides its output.
struct Handles {
    input: tokio::sync::Mutex<Option<Input>>,
    /// Its own handle, so that a resize never waits for a write.
    resizer: Mutex<Option<Resizer>>,
}

pub struct LocalPty {
    pid: Pid,
    /// Until [`Backend::pump`] takes them.
    reading: Mutex<Option<(Child, Output)>>,
    handles: Arc<Handles>,
    timings: Timings,
    /// The child is reaped.
    exited: CancellationToken,
    /// The pump is over.
    ended: CancellationToken,
    /// A stop gave up: the pump drops the terminal.
    abandon: CancellationToken,
}

impl LocalPty {
    /// Starts `argv` on a new terminal. On Linux the child dies with the calling thread, so the
    /// caller's thread must outlive the terminal: never call this from a blocking pool.
    pub fn spawn(
        argv: &[OsString],
        env: Env,
        dir: Option<&Path>,
        size: Size,
        timings: Timings,
    ) -> io::Result<Self> {
        let pty = pty::spawn(argv, env, dir, size.cols, size.rows)?;
        Ok(Self {
            pid: pty.pid,
            reading: Mutex::new(Some((pty.child, pty.output))),
            handles: Arc::new(Handles {
                input: tokio::sync::Mutex::new(Some(pty.input)),
                resizer: Mutex::new(Some(pty.resizer)),
            }),
            timings,
            exited: CancellationToken::new(),
            ended: CancellationToken::new(),
            abandon: CancellationToken::new(),
        })
    }

    fn signal(&self, signal: Signal) {
        // A group that cannot be signalled is followed by the next step.
        signal_group(self.pid, signal).ok();
    }

    async fn ended_within(&self, wait: Duration) -> bool {
        timeout_at(deadline(wait), self.ended.cancelled())
            .await
            .is_ok()
    }
}

impl Backend for LocalPty {
    fn pid(&self) -> Option<Pid> {
        Some(self.pid)
    }

    fn write(&self, data: Bytes) -> BoxFuture<'_, io::Result<()>> {
        Box::pin(async move {
            let write = async {
                match self.handles.input.lock().await.as_mut() {
                    Some(input) => input.write_all(&data).await,
                    None => Ok(()),
                }
            };
            let written = tokio::select! {
                biased;
                () = self.ended.cancelled() => return Ok(()),
                written = write => written,
            };
            // A keystroke can race the child's exit.
            match written {
                Err(_) if self.exited.is_cancelled() => Ok(()),
                written => written,
            }
        })
    }

    fn resize(&self, size: Size) -> BoxFuture<'_, io::Result<()>> {
        let resized = match lock(&self.handles.resizer).as_ref() {
            Some(resizer) => resizer.resize(size.cols, size.rows),
            None => Ok(()),
        };
        Box::pin(std::future::ready(resized))
    }

    /// The foreground group's folder, else the shell's: a running tool prints paths relative to
    /// its own.
    fn folder(&self) -> BoxFuture<'_, Option<PathBuf>> {
        let folder = (!self.exited.is_cancelled())
            .then(|| {
                let foreground = lock(&self.handles.resizer)
                    .as_ref()
                    .and_then(Resizer::foreground);
                let of = |pid: Pid| kira_os::procs::folder(pid.as_raw_nonzero().get());
                foreground.and_then(of).or_else(|| of(self.pid))
            })
            .flatten();
        Box::pin(std::future::ready(folder))
    }

    fn pump(&self, mut on_data: OnData) -> BoxFuture<'static, Exit> {
        let Some((mut child, output)) = lock(&self.reading).take() else {
            return Box::pin(std::future::ready(unknown(
                "terminal: output is already read",
            )));
        };
        let handles = self.handles.clone();
        let (exited, abandon) = (self.exited.clone(), self.abandon.clone());
        // Also when the pump is dropped.
        let ending = self.ended.clone().drop_guard();
        Box::pin(async move {
            let wait = async {
                let status = child.wait().await;
                exited.cancel();
                status
            };
            let mut output = Drain::new(
                output,
                Box::pin(exited.clone().cancelled_owned()),
                EXIT_DRAIN,
            );
            let read = async {
                let mut buf = vec![0; READ_BUF];
                loop {
                    match output.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => on_data(Bytes::copy_from_slice(&buf[..n])),
                    }
                }
            };
            let exit = tokio::select! {
                biased;
                () = abandon.cancelled() => unknown("terminal: session did not exit"),
                (status, ()) = async { tokio::join!(wait, read) } => match status {
                    Ok(status) => Exit::Code {
                        code: status.code().map_or(-1, i64::from),
                        error: String::new(),
                    },
                    Err(error) => unknown(&error.to_string()),
                },
            };
            // First, so a write that waits lets go of the input.
            drop(ending);
            handles.input.lock().await.take();
            lock(&handles.resizer).take();
            exit
        })
    }

    /// Hang-up to the group, then KILL, then the terminal is closed. A job the shell does not hang
    /// up lives on and does not stall the stop.
    fn stop(&self, _: CloseCause) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            if self.ended.is_cancelled() {
                return;
            }
            self.signal(Signal::HUP);
            if self.ended_within(self.timings.grace).await {
                return;
            }
            self.signal(Signal::KILL);
            if self.ended_within(self.timings.kill_wait).await {
                return;
            }
            self.abandon.cancel();
            if !self.ended_within(self.timings.kill_wait).await {
                let pid = self.pid.as_raw_nonzero();
                tracing::warn!(
                    scope = "terminal",
                    pid,
                    "session did not exit after SIGKILL and close"
                );
            }
        })
    }
}

fn unknown(error: &str) -> Exit {
    Exit::Code {
        code: -1,
        error: error.to_owned(),
    }
}
