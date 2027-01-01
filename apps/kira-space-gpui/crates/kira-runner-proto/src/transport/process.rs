//! A link that is a process's stdin and stdout: `docker exec -i <container> kira-runner --stdio`,
//! later `ssh -T host kira-runner --stdio`. The process is only a pipe to the daemon, which owns
//! the agents.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use kira_process::stream::{self, Exited, Pipes, Spec};
use kira_process::{Env, Group, Kill, own_env};
use tokio::time::timeout;
use tokio_util::sync::{CancellationToken, DropGuard};

use super::{ByteStream, Closing, Dial, Dialed, Transport, cancelled};
use crate::child::Stderr;

/// Bounds the stderr a link passes on; the rest is read and dropped.
pub const STDERR_CAP: usize = 64 << 10;

/// Receives stderr of a link's process. It must not block.
pub type LinkStderr = Arc<dyn Fn(&[u8]) + Send + Sync>;

/// How long `close` waits for the process to leave after its stdin ends.
const CLOSE_GRACE: Duration = Duration::from_secs(2);

#[derive(Clone, Default)]
pub struct ProcessLink {
    pub argv: Vec<OsString>,
    /// Added to this process's environment; a later entry wins.
    pub env: Env,
    /// The transport's name, `docker:<host>` or `ssh:<host>`; the program's name when empty.
    pub tag: String,
    /// Receives the first [`STDERR_CAP`] bytes of each link's stderr.
    pub stderr: Option<LinkStderr>,
}

impl ProcessLink {
    async fn start(&self, cancel: &CancellationToken) -> io::Result<Dialed> {
        if self.argv.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "transport: no command",
            ));
        }
        // The token gates the start only: the link outlives it.
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let stderr = self.stderr.clone().map(|sink| {
            let mut left = STDERR_CAP;
            Box::new(move |bytes: &[u8]| {
                let take = bytes.len().min(left);
                if take > 0 {
                    sink(&bytes[..take]);
                    left -= take;
                }
            }) as Stderr
        });
        let mut env = own_env();
        env.extend(self.env.iter().cloned());
        let kill = CancellationToken::new();
        let spec = Spec {
            argv: self.argv.clone(),
            env,
            dir: None,
            group: Group::Group,
            timeout: None,
            grace: CLOSE_GRACE,
            kill: Kill::Now,
            stderr,
        };
        let (pipes, exited, driver) = stream::start(kill.clone(), spec).await?;
        let stream = ProcessStream {
            pipes,
            exited,
            kill: kill.drop_guard(),
        };
        Ok(Dialed {
            link: Box::new(stream),
            driver,
        })
    }
}

impl Transport for ProcessLink {
    fn dial<'a>(&'a self, cancel: &'a CancellationToken) -> Dial<'a> {
        Box::pin(self.start(cancel))
    }

    fn name(&self) -> &str {
        if !self.tag.is_empty() {
            return &self.tag;
        }
        self.argv
            .first()
            .and_then(|program| Path::new(program).file_name()?.to_str())
            .unwrap_or("proc")
    }
}

struct ProcessStream {
    pipes: Pipes,
    exited: Exited,
    /// Dropping the link kills the process group.
    kill: DropGuard,
}

kira_process::forward_io!(ProcessStream, pipes);

impl ByteStream for ProcessStream {
    /// Ends stdin so the process leaves, kills its group when it does not in time, and waits. The
    /// driver must be running.
    fn close(self: Box<Self>) -> Closing {
        let Self {
            mut pipes,
            mut exited,
            kill,
        } = *self;
        Box::pin(async move {
            pipes.close_stdin();
            if timeout(CLOSE_GRACE, &mut exited).await.is_err() {
                drop(kill);
                // Nothing to tell: the link is gone either way.
                exited.await.ok();
            }
            drop(pipes);
        })
    }
}
