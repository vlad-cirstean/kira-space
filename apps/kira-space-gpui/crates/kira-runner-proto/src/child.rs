//! A child process whose stdin and stdout are one half-closable byte stream.
//! [`kira_process::run`] supervises it.

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use kira_process::{Env, Exit, Group, Kill, Options, Sink, Stdin, run};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::unix::pipe;
use tokio::sync::oneshot;
use tokio::task::coop::has_budget_remaining;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use crate::Driver;

/// What still reads after the grace: at least what a pipe holds, so a finished child's tail is
/// whole, and an end to a grandchild that writes on.
const TAIL: usize = 1 << 20;

/// Receives what a process writes to stderr. It must not block.
pub type Stderr = Box<dyn FnMut(&[u8]) + Send>;

pub(crate) struct Spec {
    pub(crate) argv: Vec<OsString>,
    pub(crate) env: Env,
    pub(crate) dir: Option<PathBuf>,
    pub(crate) group: Group,
    pub(crate) timeout: Option<Duration>,
    pub(crate) grace: Duration,
    pub(crate) kill: Kill,
    pub(crate) stderr: Option<Stderr>,
}

/// How the process ended, sent by its driver.
pub(crate) type Exited = oneshot::Receiver<io::Result<Exit>>;

/// Our ends of the child's pipes.
pub(crate) struct Pipes {
    stdin: Option<pipe::Sender>,
    stdout: Option<pipe::Receiver>,
    /// Resolves `grace` after the process ended.
    stale: Pin<Box<dyn Future<Output = ()> + Send>>,
    /// Bytes still read once stale.
    tail: Option<usize>,
}

/// Starts the process and returns once it runs; a start failure is the error. The driver
/// supervises it until it ends, `cancel` stops it the way `spec.kill` says, and dropping the
/// driver kills its group.
pub(crate) async fn start(
    cancel: CancellationToken,
    spec: Spec,
) -> io::Result<(Pipes, Exited, Driver)> {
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
        stdout: Some(stdout),
        stale,
        tail: None,
    };
    Ok((pipes, exited, driver))
}

impl Pipes {
    /// Ends the child's input; its output stays readable.
    pub(crate) fn close_stdin(&mut self) {
        self.stdin = None;
    }

    /// Drops unread output, so a child that writes on gets SIGPIPE.
    pub(crate) fn close_stdout(&mut self) {
        self.stdout = None;
    }
}

impl AsyncRead for Pipes {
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

/// `AsyncRead` and `AsyncWrite` for a type that holds [`Pipes`] in `pipes`.
macro_rules! byte_stream {
    ($name:ty) => {
        impl tokio::io::AsyncRead for $name {
            fn poll_read(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
                buf: &mut tokio::io::ReadBuf<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.pipes).poll_read(cx, buf)
            }
        }

        impl tokio::io::AsyncWrite for $name {
            fn poll_write(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
                buf: &[u8],
            ) -> std::task::Poll<std::io::Result<usize>> {
                std::pin::Pin::new(&mut self.pipes).poll_write(cx, buf)
            }

            fn poll_flush(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.pipes).poll_flush(cx)
            }

            fn poll_shutdown(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.pipes).poll_shutdown(cx)
            }
        }
    };
}

pub(crate) use byte_stream;
