//! Short commands with bounded output: argv only, no shell.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::run::{Env, Group, Kill, Options, Sink, Stdin, own_env, run as run_child};

/// From SIGTERM to SIGKILL, and the drain after the exit.
pub const GRACE: Duration = Duration::from_secs(2);
/// Bounds the stderr a caller keeps for a UI string: one line, not a log.
pub const MAX_DETAIL: usize = 4096;
pub const MAX_STDOUT: usize = 1 << 20;

#[derive(Debug)]
pub enum ToolError {
    /// Non-zero exit or a signal (code -1). `stderr` is the first line, bounded: it may carry a
    /// path or typed text.
    Exit {
        code: i32,
        stderr: String,
    },
    /// The child wrote more than [`MAX_STDOUT`].
    TooLarge,
    Cancelled,
    /// A success whose output a forked process still held.
    Incomplete,
    Start(io::Error),
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exit { code, stderr } if stderr.is_empty() => write!(f, "exit {code}"),
            Self::Exit { code, stderr } => write!(f, "exit {code}: {stderr}"),
            Self::TooLarge => f.write_str("toolexec: child output exceeds limit"),
            Self::Cancelled => f.write_str("context canceled"),
            Self::Incomplete => f.write_str("exec: WaitDelay expired before I/O complete"),
            Self::Start(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ToolError {}

/// What a run wrote to stdout, and how it ended.
#[derive(Debug)]
pub struct Output {
    pub stdout: Vec<u8>,
    /// Earlier bytes were dropped; set by [`run_io_tail`] only.
    pub truncated: bool,
    pub result: Result<(), ToolError>,
}

/// The first line of `text`, trimmed, then cut at `max` bytes on a character border.
pub fn first_line_bounded(text: &str, max: usize) -> &str {
    let line = text.split_once('\n').map_or(text, |(line, _)| line).trim();
    let mut end = line.len().min(max);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    &line[..end]
}

/// Runs `path` without input, output dropped.
pub async fn run(
    cancel: &CancellationToken,
    path: &Path,
    args: &[impl AsRef<OsStr>],
) -> Result<(), ToolError> {
    spawn(cancel, path, args, None, None, Stdin::Null, None).await
}

/// Runs with input and returns up to [`MAX_STDOUT`] bytes, also beside a failure. A `dir` or
/// `env` of `None` keeps this process's.
pub async fn run_io(
    cancel: &CancellationToken,
    path: &Path,
    args: &[impl AsRef<OsStr>],
    dir: Option<&Path>,
    env: Option<&Env>,
    stdin: &[u8],
) -> Output {
    let mut stdout = Vec::new();
    let mut overflow = false;
    let mut keep = |bytes: &[u8]| {
        if stdout.len() + bytes.len() > MAX_STDOUT {
            overflow = true;
            return ControlFlow::Break(());
        }
        stdout.extend_from_slice(bytes);
        ControlFlow::Continue(())
    };
    let result = spawn(
        cancel,
        path,
        args,
        dir,
        env,
        Stdin::Bytes(stdin),
        Some(&mut keep),
    )
    .await;
    // The overflow outranks how the child then ended.
    let result = if overflow {
        Err(ToolError::TooLarge)
    } else {
        result
    };
    if matches!(
        result,
        Err(ToolError::TooLarge | ToolError::Incomplete | ToolError::Start(_))
    ) {
        stdout.clear();
    }
    Output {
        stdout,
        truncated: false,
        result,
    }
}

/// [`run_io`] for endless output: keeps the last `tail` bytes, also when the run is cancelled or
/// fails.
pub async fn run_io_tail(
    cancel: &CancellationToken,
    path: &Path,
    args: &[impl AsRef<OsStr>],
    dir: Option<&Path>,
    env: Option<&Env>,
    stdin: &[u8],
    tail: usize,
) -> Output {
    let mut kept = TailBuffer::new(tail);
    let mut keep = |bytes: &[u8]| {
        kept.write(bytes);
        ControlFlow::Continue(())
    };
    let result = spawn(
        cancel,
        path,
        args,
        dir,
        env,
        Stdin::Bytes(stdin),
        Some(&mut keep),
    )
    .await;
    let (stdout, truncated) = kept.finish();
    Output {
        stdout,
        truncated,
        result,
    }
}

/// Keeps the last `max` bytes; compacts only at twice `max`, so each byte is copied a bounded
/// number of times.
pub struct TailBuffer {
    max: usize,
    buf: Vec<u8>,
    dropped: bool,
}

impl TailBuffer {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            buf: Vec::new(),
            dropped: false,
        }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
        if self.buf.len() > 2 * self.max {
            self.cut();
        }
    }

    fn cut(&mut self) {
        if self.buf.len() > self.max {
            self.buf.drain(..self.buf.len() - self.max);
            self.dropped = true;
        }
    }

    /// The kept bytes, and whether earlier ones were dropped.
    pub fn finish(mut self) -> (Vec<u8>, bool) {
        self.cut();
        (self.buf, self.dropped)
    }
}

type Keep<'a> = &'a mut (dyn FnMut(&[u8]) -> ControlFlow<()> + Send + 'a);

async fn spawn(
    cancel: &CancellationToken,
    path: &Path,
    args: &[impl AsRef<OsStr>],
    dir: Option<&Path>,
    env: Option<&Env>,
    stdin: Stdin<'_>,
    stdout: Option<Keep<'_>>,
) -> Result<(), ToolError> {
    let argv: Vec<OsString> = std::iter::once(path.as_os_str())
        .chain(args.iter().map(AsRef::as_ref))
        .map(OsStr::to_os_string)
        .collect();
    let mut stderr = Vec::new();
    let mut keep = |bytes: &[u8]| {
        let room = MAX_DETAIL.saturating_sub(stderr.len());
        stderr.extend_from_slice(&bytes[..bytes.len().min(room)]);
    };
    let options = Options {
        dir,
        env: env.cloned().unwrap_or_else(own_env),
        group: Group::Group,
        stdin,
        // Not `map_or`: only a constructor call shortens the sink's lifetime to `keep`'s.
        stdout: match stdout {
            Some(sink) => Sink::Until(sink),
            None => Sink::Null,
        },
        stderr: Sink::Each(&mut keep),
        timeout: None,
        grace: GRACE,
        kill: Kill::Term,
        on_start: None,
    };
    let exit = match run_child(cancel, &argv, options).await {
        Ok(exit) => exit,
        Err(_) if cancel.is_cancelled() => return Err(ToolError::Cancelled),
        Err(error) => return Err(ToolError::Start(error)),
    };
    if exit.cancelled {
        return Err(ToolError::Cancelled);
    }
    if exit.code != 0 {
        let text = String::from_utf8_lossy(&stderr);
        return Err(ToolError::Exit {
            code: exit.code,
            stderr: first_line_bounded(&text, MAX_DETAIL).to_owned(),
        });
    }
    if exit.incomplete {
        return Err(ToolError::Incomplete);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Read as _};
    use std::process::Command;

    use super::*;

    #[tokio::test]
    async fn cancel_kills_the_grandchild() {
        let dir = tempfile::tempdir().expect("temp dir");
        let fifo = dir.path().join("held");
        let made = Command::new("mkfifo").arg(&fifo).status().expect("mkfifo");
        assert!(made.success());
        // The shell and the grandchild hold the fifo; its end is the proof that both died.
        let script = format!(
            "exec 3>'{}'; (trap '' TERM; exec sleep 30) & echo ready >&3; sleep 30",
            fifo.display()
        );
        let cancel = CancellationToken::new();
        let (ready, started) = tokio::sync::oneshot::channel();
        let reader = tokio::task::spawn_blocking(move || {
            let mut held = BufReader::new(std::fs::File::open(fifo).expect("open fifo"));
            let mut line = String::new();
            held.read_line(&mut line).expect("ready line");
            ready.send(()).expect("test waits");
            held.read_to_end(&mut Vec::new()).expect("end of file");
        });
        let args = ["-c", script.as_str()];
        let (result, ()) = tokio::join!(run(&cancel, Path::new("/bin/sh"), &args), async {
            started.await.expect("ready");
            cancel.cancel();
        });
        assert!(matches!(result, Err(ToolError::Cancelled)), "{result:?}");
        reader.await.expect("reader");
    }

    #[test]
    fn tail_buffer() {
        let cases: [(&str, usize, &[&str], &str, bool); 5] = [
            ("empty", 4, &[], "", false),
            ("exact fit", 4, &["ab", "cd"], "abcd", false),
            ("wraps", 4, &["abc", "def"], "cdef", true),
            ("one big write", 3, &["abcdefgh"], "fgh", true),
            (
                "many small writes past two caps",
                3,
                &["a", "b", "c", "d", "e", "f", "g", "h", "i"],
                "ghi",
                true,
            ),
        ];
        for (name, max, writes, want, cut) in cases {
            let mut buffer = TailBuffer::new(max);
            for write in writes {
                buffer.write(write.as_bytes());
            }
            assert_eq!(buffer.finish(), (want.as_bytes().to_vec(), cut), "{name}");
        }
    }
}
