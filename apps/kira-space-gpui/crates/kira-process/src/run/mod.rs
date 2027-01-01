//! One supervised child: its own process group, a deadline, a token, and a bounded drain of its
//! output after it ended.

#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::ops::ControlFlow;
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use kira_base::clock::deadline;
use process_wrap::tokio::{CommandWrap, ProcessSession};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process_group};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::ChildStdin;
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::CancellationToken;

use crate::locate::look_path;

/// The whole environment of a child; a later entry of a name wins.
pub type Env = Vec<(OsString, OsString)>;

/// This process's environment.
pub fn own_env() -> Env {
    std::env::vars_os().collect()
}

pub enum Group {
    /// A new session, so no controlling terminal.
    Session,
    /// A new process group only.
    Group,
}

pub enum Kill {
    /// SIGTERM, then SIGKILL after the grace.
    Term,
    /// SIGKILL at once when the token is cancelled. A deadline still gets SIGTERM first.
    Now,
}

pub enum Stdin<'a> {
    Null,
    Bytes(&'a [u8]),
    /// `run` drops its copy right after the start.
    File(File),
}

/// Where one output stream goes. A sink runs inside the future of `run` and must not block.
pub enum Sink<'a> {
    Null,
    Each(&'a mut (dyn FnMut(&[u8]) + Send)),
    /// Like `Each`; on `Break` the pipe is closed, so a child that writes on gets SIGPIPE.
    Until(&'a mut (dyn FnMut(&[u8]) -> ControlFlow<()> + Send)),
    /// `run` drops its copy right after the start.
    File(File),
}

/// Called with the pid once the child runs. What it returns is dropped when the run is over,
/// after the group got its last signal.
pub type OnStart<'a> = Box<dyn FnOnce(Pid) -> Box<dyn Send + 'a> + Send + 'a>;

pub struct Options<'a> {
    pub dir: Option<&'a Path>,
    pub env: Env,
    pub group: Group,
    pub stdin: Stdin<'a>,
    pub stdout: Sink<'a>,
    pub stderr: Sink<'a>,
    pub timeout: Option<Duration>,
    /// From SIGTERM to SIGKILL, and how long output is read after the exit or the cancel.
    pub grace: Duration,
    pub kill: Kill,
    pub on_start: Option<OnStart<'a>>,
}

#[derive(Debug)]
pub struct Exit {
    /// -1 when a signal ended the child.
    pub code: i32,
    pub signal: Option<i32>,
    pub timed_out: bool,
    pub cancelled: bool,
    /// Reading stopped while a group member still held stdout or stderr, so output may be short.
    pub incomplete: bool,
}

/// Signals the whole process group of `pid`. A group that is gone is success.
pub fn signal_group(pid: Pid, signal: Signal) -> io::Result<()> {
    match kill_process_group(pid, signal) {
        Ok(()) | Err(Errno::SRCH) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// What a dropped `run` leaves behind is killed here.
struct Guard<'a> {
    group: Option<Pid>,
    done: Option<Box<dyn Send + 'a>>,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if let Some(pid) = self.group.take() {
            // Nothing to tell: the group may be gone.
            signal_group(pid, Signal::KILL).ok();
        }
        // After the signal: the owner of `done` must see the group dead.
        drop(self.done.take());
        note("done");
    }
}

#[cfg(test)]
thread_local! {
    static EVENTS: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The order of signals, which only a test reads.
fn note(_event: &'static str) {
    #[cfg(test)]
    EVENTS.with_borrow_mut(|events| events.push(_event));
}

/// Runs `argv` until it exits, the deadline passes or `cancel` fires. The error is a start
/// failure, a wait error, or a broken copy of the input or output of a successful child.
pub async fn run(
    cancel: &CancellationToken,
    argv: &[OsString],
    options: Options<'_>,
) -> io::Result<Exit> {
    let Options {
        dir,
        env,
        group,
        stdin,
        mut stdout,
        mut stderr,
        timeout,
        grace,
        kill,
        on_start,
    } = options;
    if timeout == Some(Duration::ZERO) {
        return Err(invalid("procgroup: Opts.Timeout must be positive"));
    }
    let Some((program, args)) = argv.split_first() else {
        return Err(invalid("procgroup: empty argv"));
    };
    if cancel.is_cancelled() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "context canceled",
        ));
    }

    // A bare name is looked up in this process's `PATH`, not in the child's.
    let found = if program.as_encoded_bytes().contains(&b'/') {
        None
    } else {
        let path = std::env::var_os("PATH");
        Some(look_path(program, path.as_deref()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("exec: {program:?}: executable file not found in $PATH"),
            )
        })?)
    };
    let mut wrapped = CommandWrap::with_new(
        found
            .as_deref()
            .map_or(program.as_os_str(), Path::as_os_str),
        |_| {},
    );
    let command = wrapped.command_mut();
    if found.is_some() {
        command.arg0(program);
    }
    command.args(args).env_clear().envs(env);
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let input = match stdin {
        Stdin::Null => {
            command.stdin(Stdio::null());
            None
        }
        Stdin::Bytes(bytes) => {
            command.stdin(Stdio::piped());
            Some(bytes)
        }
        Stdin::File(file) => {
            command.stdin(Stdio::from(file));
            None
        }
    };
    command.stdout(stdio(&mut stdout));
    command.stderr(stdio(&mut stderr));
    if let Group::Group = group {
        command.process_group(0);
    }
    if let Group::Session = group {
        wrapped.wrap(ProcessSession);
    }
    let mut child = wrapped.spawn()?;
    if let Group::Session = group {
        // The wrapper's `wait` reaps the whole group; the engine waits for the leader alone.
        child = child.into_inner();
    }
    // The command holds the files given to the child; its end of file must not wait for us.
    drop(wrapped);
    let pid = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw)
        .ok_or_else(|| io::Error::other("procgroup: the child has no pid"))?;
    let mut guard = Guard {
        group: Some(pid),
        done: None,
    };
    guard.done = on_start.map(|started| started(pid));

    let stdin_pipe = child.stdin().take();
    let stdout_pipe = child.stdout().take();
    let stderr_pipe = child.stderr().take();
    let mut io = Some(Box::pin(async {
        let (input, out, err) = tokio::join!(
            feed(stdin_pipe, input),
            pump(stdout_pipe, stdout),
            pump(stderr_pipe, stderr),
        );
        input.and(out).and(err)
    }));

    let ends_at = timeout.map(deadline);
    let mut status: Option<ExitStatus> = None;
    let mut copied: io::Result<()> = Ok(());
    let mut deadline_fired = false;
    let mut stopped = false;
    let mut incomplete = false;
    // Both are armed by the first of the stop and the exit; only the stop arms the escalation.
    let mut escalate_at: Option<Instant> = None;
    let mut drain_at: Option<Instant> = None;

    while status.is_none() || io.is_some() {
        let stop_by: Option<Signal> = tokio::select! {
            biased;
            exit = child.wait(), if status.is_none() => {
                status = Some(exit?);
                // No signal from a timer after the reap: the id may be another group's.
                escalate_at = None;
                if !stopped {
                    guard.group = None;
                }
                drain_at.get_or_insert_with(|| deadline(grace));
                None
            }
            result = async {
                match io.as_mut() {
                    Some(copy) => copy.await,
                    None => std::future::pending().await,
                }
            }, if io.is_some() => {
                copied = result;
                io = None;
                None
            }
            () = cancel.cancelled(), if !stopped && status.is_none() => {
                Some(match kill {
                    Kill::Term => Signal::TERM,
                    Kill::Now => Signal::KILL,
                })
            }
            () = sleep_until(ends_at.unwrap_or_else(|| deadline(Duration::ZERO))),
                if ends_at.is_some() && !stopped && status.is_none() =>
            {
                deadline_fired = true;
                Some(Signal::TERM)
            }
            () = sleep_until(escalate_at.unwrap_or_else(|| deadline(Duration::ZERO))), if escalate_at.is_some() => {
                note("escalate");
                signal_group(pid, Signal::KILL).ok();
                escalate_at = None;
                None
            }
            () = sleep_until(drain_at.unwrap_or_else(|| deadline(Duration::ZERO))),
                if drain_at.is_some() && io.is_some() =>
            {
                incomplete = true;
                io = None;
                if status.is_none() {
                    signal_group(pid, Signal::KILL).ok();
                }
                None
            }
        };
        if let Some(signal) = stop_by {
            stopped = true;
            note("stop");
            // The group may be gone; the wait tells.
            signal_group(pid, signal).ok();
            if signal == Signal::TERM {
                escalate_at = Some(deadline(grace));
            }
            drain_at.get_or_insert_with(|| deadline(grace));
        }
    }
    let Some(status) = status else {
        return Err(io::Error::other("procgroup: the child was not reaped"));
    };

    let timed_out = (deadline_fired || ends_at.is_some_and(|at| deadline(Duration::ZERO) >= at))
        && !cancel.is_cancelled();
    let cancelled = !timed_out && cancel.is_cancelled();
    if timed_out || cancelled {
        // The exit ends only the leader: a member that ignored SIGTERM may still run.
        note("final-kill");
        signal_group(pid, Signal::KILL).ok();
    }
    guard.group = None;
    drop(guard);

    let failed = copied.err();
    if let Some(error) = failed
        && status.success()
        && !timed_out
        && !cancelled
        && !incomplete
    {
        return Err(error);
    }
    Ok(Exit {
        code: status.code().unwrap_or(-1),
        signal: status.signal(),
        timed_out,
        cancelled,
        incomplete,
    })
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn stdio(sink: &mut Sink<'_>) -> Stdio {
    match sink {
        Sink::Null => Stdio::null(),
        Sink::Each(_) | Sink::Until(_) => Stdio::piped(),
        Sink::File(_) => match std::mem::replace(sink, Sink::Null) {
            Sink::File(file) => Stdio::from(file),
            _ => Stdio::null(),
        },
    }
}

/// Writes the input and closes the pipe. A child that closed it early is no error.
async fn feed(pipe: Option<ChildStdin>, input: Option<&[u8]>) -> io::Result<()> {
    let (Some(mut pipe), Some(input)) = (pipe, input) else {
        return Ok(());
    };
    match pipe.write_all(input).await {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error),
        _ => Ok(()),
    }
}

async fn pump(pipe: Option<impl AsyncRead + Unpin>, mut sink: Sink<'_>) -> io::Result<()> {
    let Some(mut pipe) = pipe else {
        return Ok(());
    };
    let mut chunk = vec![0; 32 << 10];
    loop {
        let read = pipe.read(&mut chunk).await?;
        if read == 0 {
            return Ok(());
        }
        match &mut sink {
            Sink::Each(each) => each(&chunk[..read]),
            Sink::Until(until) => {
                if until(&chunk[..read]).is_break() {
                    return Ok(());
                }
            }
            Sink::Null | Sink::File(_) => {}
        }
    }
}
