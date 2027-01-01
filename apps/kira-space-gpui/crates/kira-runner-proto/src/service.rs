//! One service process (`git upload-pack`, `receive-pack`) as a byte stream: writes feed its
//! stdin, reads drain its stdout, shutdown ends its input.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::time::Duration;

use kira_process::{Env, Exit, Group, Kill};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::child::{self, Pipes, Spec, Stderr, byte_stream};
use crate::transport::cancelled;

/// Bounds one service process: a fetch or push of an enormous history.
const MAX_RUN: Duration = Duration::from_secs(24 * 60 * 60);

pub struct Service {
    pipes: Pipes,
    task: JoinHandle<io::Result<Exit>>,
}

byte_stream!(Service);

impl Service {
    /// Runs `argv` in its own session with exactly `env`. `cancel` stops it with SIGTERM, then
    /// SIGKILL after `grace`. Dropping the service ends its input and leaves it to finish.
    pub async fn start(
        cancel: &CancellationToken,
        argv: Vec<OsString>,
        env: Env,
        dir: &Path,
        stderr: Option<Stderr>,
        grace: Duration,
    ) -> io::Result<Self> {
        let spec = Spec {
            argv,
            env,
            dir: Some(dir.to_path_buf()),
            group: Group::Session,
            timeout: Some(MAX_RUN),
            grace,
            kill: Kill::Term,
            stderr,
        };
        let (pipes, task) = child::start(cancel.clone(), spec).await?;
        Ok(Self { pipes, task })
    }

    /// Ends stdin and drops unread output; the process ends at its end of input or on SIGPIPE.
    pub fn close(&mut self) {
        self.pipes.close_stdin();
        self.pipes.close_stdout();
    }

    /// The process's end as a result: `Ok` on status 0.
    pub async fn wait(self) -> io::Result<()> {
        let exit = self.task.await.map_err(io::Error::other)??;
        if exit.cancelled {
            return Err(cancelled());
        }
        if exit.code != 0 {
            return Err(io::Error::other(format!("exit status {}", exit.code)));
        }
        if exit.timed_out {
            return Err(io::Error::other("timed out"));
        }
        Ok(())
    }
}
