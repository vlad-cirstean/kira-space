//! A child that may outlive this process: an installer that waits for the app to end. It runs in a
//! session of its own in `/`, reads nothing, writes its errors to a file and talks on its output.

use std::any::Any;
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use process_wrap::tokio::ProcessSession;
use rustix::process::{Pid, Signal};
use tokio::io::AsyncReadExt as _;
use tokio::process::{Child, ChildStdout};
use tokio::time::timeout;

use crate::lines::{Lines, MAX_LINE};
use crate::run::{Env, signal_group};
use crate::start;

/// Dropping it kills the child's group; [`Handoff::release`] lets the child live on.
pub struct Handoff {
    pid: Pid,
    child: Option<Child>,
    stdout: ChildStdout,
}

/// Starts `argv`. Nothing of this process ties the child: it is not killed with a thread and holds
/// no pipe but its output, which nobody reads after a release.
pub fn handoff(argv: &[OsString], env: Env, stderr: File) -> io::Result<Handoff> {
    let mut wrapped = start::command_of(argv, env, Some(Path::new("/")))?;
    wrapped
        .command_mut()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr));
    wrapped.wrap(ProcessSession);
    let child: Box<dyn Any> = {
        let _starting = start::lock();
        wrapped.spawn()?.into_inner()
    };
    let mut child = *child
        .downcast::<Child>()
        .map_err(|_| io::Error::other("the session wrapper holds no child"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("the child has no pipe"))?;
    Ok(Handoff {
        pid: start::pid_of(&child)?,
        child: Some(child),
        stdout,
    })
}

impl Handoff {
    pub fn pid(&self) -> Pid {
        self.pid
    }

    /// The first line of the output, without its newline; `None` when the output ends before one.
    /// Call it once: what follows the line is dropped.
    pub async fn first_line(&mut self) -> io::Result<Option<String>> {
        let mut lines = Lines::new(MAX_LINE);
        let mut buffer = [0u8; 4096];
        let mut found = None;
        while found.is_none() {
            let read = self.stdout.read(&mut buffer).await?;
            let keep = |line: &[u8], _| {
                found.get_or_insert_with(|| String::from_utf8_lossy(line).into_owned());
            };
            if read == 0 {
                lines.flush(keep);
                break;
            }
            lines.write(&buffer[..read], keep);
        }
        Ok(found)
    }

    /// Waits for the exit of the child, up to `limit`.
    pub async fn wait(&mut self, limit: Duration) {
        if let Some(child) = self.child.as_mut()
            && timeout(limit, child.wait()).await.is_ok()
        {
            self.child = None;
        }
    }

    /// The child and its group live on, whatever becomes of this process.
    pub fn release(mut self) {
        // The runtime reaps an exit it still sees.
        self.child = None;
    }

    /// Ends the group: TERM, and KILL after `grace`.
    pub async fn end(mut self, grace: Duration) -> io::Result<()> {
        if self.child.is_none() {
            return Ok(());
        }
        signal_group(self.pid, Signal::TERM)?;
        self.wait(grace).await;
        if self.child.is_some() {
            signal_group(self.pid, Signal::KILL)?;
            if let Some(mut child) = self.child.take() {
                child.wait().await?;
            }
        }
        Ok(())
    }
}

impl Drop for Handoff {
    fn drop(&mut self) {
        if self.child.is_some() {
            // Nothing to tell: the group may be gone.
            signal_group(self.pid, Signal::KILL).ok();
        }
    }
}
