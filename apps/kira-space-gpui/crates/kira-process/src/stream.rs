//! A child process read and written while it runs, as one half-closable byte stream or as its two
//! ends. A reader that stops holds the child back. [`crate::run()`] supervises it.

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::unix::pipe;
use tokio::sync::oneshot;
use tokio::task::coop::has_budget_remaining;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use crate::run::{Env, Exit, Group, Kill, Options, Sink, Stdin, run};

/// Drives one child. The caller spawns it and keeps track of it: nothing moves until it runs, and
/// dropping it kills the child's group.
pub type Driver = Pin<Box<dyn Future<Output = ()> + Send>>;

/// What still reads after the grace: at least what a pipe holds, so a finished child's tail is
/// whole, and an end to a grandchild that writes on.
const TAIL: usize = 1 << 20;

/// Receives what a process writes to stderr. It must not block.
pub type Stderr = Box<dyn FnMut(&[u8]) + Send>;

pub struct Spec {
    pub argv: Vec<OsString>,
    pub env: Env,
    pub dir: Option<PathBuf>,
    pub group: Group,
    pub timeout: Option<Duration>,
    pub grace: Duration,
    pub kill: Kill,
    pub stderr: Option<Stderr>,
}

/// How the process ended, sent by its driver.
pub type Exited = oneshot::Receiver<io::Result<Exit>>;

/// Our ends of the child's pipes.
pub struct Pipes {
    stdin: Option<pipe::Sender>,
    stdout: Output,
}

/// The read end of a child's stdout. It ends once the child ended and the pipe is drained, also
/// while a grandchild still holds it.
pub struct Output {
    stdout: Option<pipe::Receiver>,
    /// Resolves `grace` after the process ended.
    stale: Pin<Box<dyn Future<Output = ()> + Send>>,
    /// Bytes still read once stale.
    tail: Option<usize>,
}

/// Starts the process and returns once it runs; a start failure is the error. The driver
/// supervises it until it ends, `cancel` stops it the way `spec.kill` says, and dropping the
/// driver kills its group.
pub async fn start(cancel: CancellationToken, spec: Spec) -> io::Result<(Pipes, Exited, Driver)> {
    let (child_in, ours_in) = io::pipe()?;
    let (ours_out, child_out) = io::pipe()?;
    let stdin = pipe::Sender::from_owned_fd(OwnedFd::from(ours_in))?;
    let stdout = pipe::Receiver::from_owned_fd(OwnedFd::from(ours_out))?;
    let ended = CancellationToken::new();
    let (started, mut running) = oneshot::channel();
    let (report, mut exited) = oneshot::channel();
    let on_end = ended.clone().drop_guard();
    let grace = spec.grace;

    let mut driver: Driver = Box::pin(async move {
        let _on_end = on_end;
        let mut keep = spec.stderr;
        let stderr = match &mut keep {
            Some(sink) => Sink::Each(sink.as_mut()),
            None => Sink::Null,
        };
        let options = Options {
            dir: spec.dir.as_deref(),
            env: spec.env,
            group: spec.group,
            stdin: Stdin::File(File::from(OwnedFd::from(child_in))),
            stdout: Sink::File(File::from(OwnedFd::from(child_out))),
            stderr,
            timeout: spec.timeout,
            grace: spec.grace,
            kill: spec.kill,
            on_start: Some(Box::new(move |_| {
                // The caller may have given up; the run goes on.
                started.send(()).ok();
                Box::new(())
            })),
        };
        // Nobody may be waiting for the exit.
        report.send(run(&cancel, &spec.argv, options).await).ok();
    });

    // The first poll starts the process.
    let finished = tokio::select! {
        biased;
        () = &mut driver => true,
        Ok(()) = &mut running => false,
    };
    if finished {
        if running.try_recv().is_err() {
            return Err(match exited.try_recv() {
                Ok(Err(error)) => error,
                _ => io::Error::other("the process ended without a start"),
            });
        }
        // Done already; a completed future is not polled again.
        driver = Box::pin(std::future::ready(()));
    }
    let stale = Box::pin(async move {
        ended.cancelled_owned().await;
        sleep(grace).await;
    });
    let pipes = Pipes {
        stdin: Some(stdin),
        stdout: Output {
            stdout: Some(stdout),
            stale,
            tail: None,
        },
    };
    Ok((pipes, exited, driver))
}

impl Pipes {
    /// Ends the child's input; its output stays readable.
    pub fn close_stdin(&mut self) {
        self.stdin = None;
    }

    /// Drops unread output, so a child that writes on gets SIGPIPE.
    pub fn close_stdout(&mut self) {
        self.stdout.stdout = None;
    }

    /// The two ends apart, for a caller that reads and writes at once. Dropping the input end ends
    /// the child's input.
    pub fn into_split(self) -> (Output, Option<pipe::Sender>) {
        (self.stdout, self.stdin)
    }
}

impl AsyncRead for Pipes {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stdout).poll_read(cx, buf)
    }
}

impl AsyncRead for Output {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if this.tail.is_none() && this.stale.as_mut().poll(cx).is_ready() {
            this.tail = Some(TAIL);
        }
        let Some(stdout) = this.stdout.as_mut() else {
            return Poll::Ready(Ok(()));
        };
        if this.tail == Some(0) {
            this.stdout = None;
            return Poll::Ready(Ok(()));
        }
        let before = buf.filled().len();
        match Pin::new(stdout).poll_read(cx, buf) {
            Poll::Ready(result) => {
                if let Some(left) = &mut this.tail {
                    *left = left.saturating_sub(buf.filled().len() - before);
                }
                Poll::Ready(result)
            }
            // Nothing buffered and the grace is over: a grandchild holds the pipe.
            // A task out of budget gets `Pending` with data still there.
            Poll::Pending if this.tail.is_some() && has_budget_remaining() => {
                this.stdout = None;
                Poll::Ready(Ok(()))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl AsyncWrite for Pipes {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.stdin.as_mut() {
            Some(stdin) => Pin::new(stdin).poll_write(cx, buf),
            None => Poll::Ready(Err(io::ErrorKind::BrokenPipe.into())),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Some(stdin) = self.stdin.as_mut() {
            ready!(Pin::new(stdin).poll_flush(cx))?;
        }
        self.close_stdin();
        Poll::Ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    use super::*;
    use crate::run::own_env;

    fn spec(script: &str) -> Spec {
        Spec {
            argv: ["/bin/sh", "-c", script].map(OsString::from).to_vec(),
            env: own_env(),
            dir: None,
            group: Group::Group,
            timeout: None,
            grace: Duration::from_secs(2),
            kill: Kill::Term,
            stderr: None,
        }
    }

    #[tokio::test]
    async fn a_reader_that_stops_holds_the_writer_back_and_loses_nothing() {
        const SIZE: usize = 4 << 20;
        let script = format!("head -c {SIZE} /dev/zero");
        let (pipes, mut exited, driver) = start(CancellationToken::new(), spec(&script))
            .await
            .expect("start");
        let driver = tokio::spawn(driver);
        let (mut stdout, stdin) = pipes.into_split();
        drop(stdin);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(exited.try_recv().is_err(), "the writer ran on unread");
        let mut all = Vec::new();
        stdout.read_to_end(&mut all).await.expect("read");
        assert_eq!(all.len(), SIZE);
        assert_eq!(exited.await.expect("driver").expect("run").code, 0);
        driver.await.expect("driver");
    }

    #[tokio::test]
    async fn stderr_drains_while_nobody_reads() {
        let mut spec = spec("head -c 2097152 /dev/zero >&2; echo done");
        spec.stderr = Some(Box::new(|_| {}));
        let (mut pipes, exited, driver) =
            start(CancellationToken::new(), spec).await.expect("start");
        let driver = tokio::spawn(driver);
        pipes.shutdown().await.expect("shutdown");
        assert_eq!(exited.await.expect("driver").expect("run").code, 0);
        let mut out = String::new();
        pipes.read_to_string(&mut out).await.expect("read");
        assert_eq!(out, "done\n");
        driver.await.expect("driver");
    }
}
