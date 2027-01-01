//! The child of a session: its start, the pumps of its output into the journal, and its end.

use std::ffi::OsString;
use std::io;
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::ExitStatus;
use std::sync::Arc;

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, join};
use kira_process::drain::{Drain, Ended};
use kira_process::{Env, Pid, Signal, pty, signal_group, start};
use kira_runner_journal::Kind;
use kira_runner_proto::message::{MODE_PTY, STREAM_STDERR, STREAM_STDOUT, SpawnSpec};
use kira_runner_proto::payload::{self, ExitPayload, LinePayload, MAX_LINE};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite};
use tokio::process::Child;
use tokio_util::sync::CancellationToken;

use crate::session::Session;

const DEFAULT_COLS: u16 = 80;
const DEFAULT_ROWS: u16 = 24;
const READ: usize = 32 << 10;

pub(crate) enum Outputs {
    Pty(pty::Output),
    Pipes(tokio::process::ChildStdout, tokio::process::ChildStderr),
}

pub(crate) struct Started {
    pub(crate) pid: Pid,
    pub(crate) child: Child,
    pub(crate) stdin: Box<dyn AsyncWrite + Send + Unpin>,
    pub(crate) resizer: Option<pty::Resizer>,
    pub(crate) outputs: Outputs,
}

/// The environment the spec names, else `user`; the spec's additions either way.
pub(crate) fn environment(spec: &SpawnSpec, user: Env) -> Env {
    let pair = |entry: &String| {
        entry
            .split_once('=')
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
    };
    let mut env: Env = if spec.env.is_empty() {
        user
    } else {
        spec.env.iter().filter_map(pair).collect()
    };
    env.extend(spec.add_env.iter().filter_map(pair));
    env
}

/// Starts the child of `spec`. Call it on the start thread only: on Linux the child dies with
/// the thread that started it.
pub(crate) fn start_child(spec: &SpawnSpec, env: Env) -> io::Result<Started> {
    let argv: Vec<OsString> = spec.argv.iter().map(OsString::from).collect();
    let dir = (!spec.dir.is_empty()).then(|| Path::new(&spec.dir));
    if spec.mode == MODE_PTY {
        let size = |value, default| if value == 0 { default } else { value };
        let started = pty::spawn(
            &argv,
            env,
            dir,
            size(spec.cols, DEFAULT_COLS),
            size(spec.rows, DEFAULT_ROWS),
        )?;
        return Ok(Started {
            pid: started.pid,
            child: started.child,
            stdin: Box::new(started.input),
            resizer: Some(started.resizer),
            outputs: Outputs::Pty(started.output),
        });
    }
    let started = start::piped(&argv, env, dir)?;
    Ok(Started {
        pid: started.pid,
        child: started.child,
        stdin: Box::new(started.stdin),
        resizer: None,
        outputs: Outputs::Pipes(started.stdout, started.stderr),
    })
}

/// Pumps the child's output into the journal, then journals its exit. The future of each pump
/// says whether the grace cut it, which means something still held the other end.
pub(crate) fn supervise(session: &Arc<Session>, mut child: Child, pid: Pid, outputs: Outputs) {
    let exited = CancellationToken::new();
    let grace = session.config().drain_grace;
    let ended = || -> Ended { Box::pin(exited.clone().cancelled_owned()) };
    let pumps: BoxFuture<'static, bool> = match outputs {
        Outputs::Pty(output) => {
            let output = Drain::new(output, ended(), grace);
            pump_terminal(Arc::clone(session), output).boxed()
        }
        Outputs::Pipes(stdout, stderr) => {
            let stdout = pump_lines(
                Arc::clone(session),
                Drain::new(stdout, ended(), grace),
                STREAM_STDOUT,
            );
            let stderr = pump_lines(
                Arc::clone(session),
                Drain::new(stderr, ended(), grace),
                STREAM_STDERR,
            );
            join(stdout, stderr).map(|(out, err)| out || err).boxed()
        }
    };
    let session = Arc::clone(session);
    let spawner = session.spawner().clone();
    spawner.spawn(async move {
        let kill = || {
            if let Err(error) = signal_group(pid, Signal::KILL) {
                tracing::warn!(session = %session.id(), error = %error.kind(), "group not killed");
            }
        };
        let mut pumps = pumps;
        let mut cut = None;
        let status = tokio::select! {
            status = child.wait() => status,
            pumped = &mut pumps => {
                cut = Some(pumped);
                child.wait().await
            }
        };
        exited.cancel();
        let cut = match cut {
            Some(cut) => cut,
            // A member of the group may still hold the pipe or terminal: end the group. The
            // pumps then read what is left.
            None => match tokio::time::timeout(grace, &mut pumps).await {
                Ok(cut) => cut,
                Err(_) => {
                    kill();
                    pumps.await;
                    false
                }
            },
        };
        if cut {
            kill();
        }
        session.exit(exit_of(status, session.now())).await;
    });
}

/// The exit code, or -1 and the signal when a signal ended the child.
fn exit_of(status: io::Result<ExitStatus>, at: i64) -> ExitPayload {
    let (code, signal) = match status {
        Ok(status) => (
            status.code().map_or(-1, i64::from),
            status.signal().map_or(0, i64::from),
        ),
        Err(_) => (-1, 0),
    };
    ExitPayload {
        code,
        signal,
        lost: false,
        at,
    }
}

/// Journals the terminal's bytes. Reading stops while the disk is full, so the child blocks on
/// its write and no byte is dropped.
async fn pump_terminal(session: Arc<Session>, mut output: Drain<pty::Output>) -> bool {
    let mut buffer = vec![0; READ];
    loop {
        let read = tokio::select! {
            read = output.read(&mut buffer) => read,
            () = session.hangup.cancelled() => break,
            () = session.spawner().token().cancelled() => break,
        };
        let Ok(count @ 1..) = read else { break };
        let bytes = buffer[..count].to_vec();
        if !session.push_output(Kind::Output, bytes).await {
            break;
        }
    }
    output.was_cut()
}

/// Journals one record per line; a line over [`MAX_LINE`] goes out in chunks.
async fn pump_lines<R>(session: Arc<Session>, mut output: Drain<R>, stream: u8) -> bool
where
    R: AsyncRead + Send + Unpin,
{
    let emit = async |text: &[u8], partial: bool| {
        let line = LinePayload {
            stream,
            partial,
            text: text.to_vec(),
            at: session.now(),
        };
        match payload::encode(&line) {
            Ok(bytes) => session.push_output(Kind::Line, bytes).await,
            Err(_) => false,
        }
    };
    let mut buffer = vec![0; MAX_LINE];
    let mut held = 0;
    loop {
        let read = tokio::select! {
            read = output.read(&mut buffer[held..]) => read,
            () = session.spawner().token().cancelled() => break,
        };
        let Ok(count @ 1..) = read else { break };
        let filled = held + count;
        let mut from = 0;
        while let Some(end) = buffer[from..filled].iter().position(|byte| *byte == b'\n') {
            if !emit(&buffer[from..from + end], false).await {
                return output.was_cut();
            }
            from += end + 1;
        }
        buffer.copy_within(from..filled, 0);
        held = filled - from;
        if held == MAX_LINE {
            if !emit(&buffer, true).await {
                return output.was_cut();
            }
            held = 0;
        }
    }
    if held > 0 {
        emit(&buffer[..held], false).await;
    }
    output.was_cut()
}
