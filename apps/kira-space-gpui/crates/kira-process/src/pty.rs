//! A child on a pseudo-terminal, in a session of its own with that terminal as its controlling one.
//! Nothing signals or reaps it but the caller.

use std::ffi::OsString;
use std::io;
use std::os::fd::{AsFd as _, OwnedFd};
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use rustix::io::Errno;
use rustix::process::Pid;
use rustix::termios::{Winsize, tcgetpgrp, tcsetwinsize};
use tokio::io::{AsyncRead, ReadBuf};
use tokio::process::Child;

use crate::run::Env;
use crate::start;

pub struct Pty {
    /// Also the id of its process group.
    pub pid: Pid,
    pub child: Child,
    pub output: Output,
    pub input: Input,
    pub resizer: Resizer,
}

/// What the terminal shows. It ends when no process holds the terminal any more.
pub struct Output(pty_process::OwnedReadPty);

/// What is typed into the terminal.
pub struct Input(pty_process::OwnedWritePty);

/// Sets the size, also while a write waits. The terminal closes once this, [`Output`] and
/// [`Input`] are all dropped.
pub struct Resizer(OwnedFd);

impl Resizer {
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let size = Winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        Ok(tcsetwinsize(&self.0, size)?)
    }

    /// The process group that has the terminal. `None` when the system names none.
    pub fn foreground(&self) -> Option<Pid> {
        tcgetpgrp(&self.0).ok()
    }
}

impl AsyncRead for Output {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match ready!(Pin::new(&mut self.0).poll_read(cx, buf)) {
            // Linux answers so once every holder of the terminal is gone.
            Err(error) if error.raw_os_error() == Some(Errno::IO.raw_os_error()) => {
                Poll::Ready(Ok(()))
            }
            read => Poll::Ready(read),
        }
    }
}

crate::forward_write!(Input, 0);

/// Starts `argv` on a new terminal of `cols` by `rows`. On Linux the child dies with the calling
/// thread ([`kira_os::child::die_with_parent`]). The child takes a hang-up even when this process
/// ignores it ([`kira_os::child::default_hangup`]). Needs a tokio runtime.
pub fn spawn(
    argv: &[OsString],
    env: Env,
    dir: Option<&Path>,
    cols: u16,
    rows: u16,
) -> io::Result<Pty> {
    let mut command = start::owned_command(argv, env, dir)?.into_command();
    kira_os::child::default_hangup(command.as_std_mut());
    let command = pty_process::Command::from(command);
    // Held from the opening of the terminal: it is not close-on-exec at once.
    let _starting = start::lock();
    let (pty, pts) = pty_process::open().map_err(failed)?;
    let resizer = Resizer(pty.as_fd().try_clone_to_owned()?);
    resizer.resize(cols, rows)?;
    // The command and the child's end are consumed here, so no copy of them stays with us.
    let child = command.spawn(pts).map_err(failed)?;
    let (output, input) = pty.into_split();
    Ok(Pty {
        pid: start::pid_of(&child)?,
        child,
        output: Output(output),
        input: Input(input),
        resizer,
    })
}

fn failed(error: pty_process::Error) -> io::Error {
    match error {
        pty_process::Error::Io(error) => error,
        pty_process::Error::Rustix(errno) => errno.into(),
        other => io::Error::other(other.to_string()),
    }
}
