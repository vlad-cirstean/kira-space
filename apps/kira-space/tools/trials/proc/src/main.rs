//! `trial-shell` times the login shell question with the user's own shell and prints variable names
//! only, never values. `Kira Trial.app` starts it for its button "Shell".

use std::process::{ExitCode, Stdio};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal};
use tokio::io::AsyncReadExt;
use tokio::process::Child;
use tokio::time::timeout;

const MARKER: &str = "__TRIAL_ENV__";
const PROBE_LIMIT: Duration = Duration::from_secs(5);
const DRAIN: Duration = Duration::from_millis(500);

fn pid_of(child: &Child) -> Option<Pid> {
    child.id().and_then(|id| Pid::from_raw(id.cast_signed()))
}

struct Collected {
    out: Vec<u8>,
    timed_out: bool,
}

/// Waits for `child` up to `limit`, then kills its group. The pipe is read for at most `DRAIN`
/// more, so a holder outside the group cannot keep the call open.
async fn collect(mut child: Child, limit: Duration) -> std::io::Result<Collected> {
    let mut pipe = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("no pipe"))?;
    let group = pid_of(&child);
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    let mut eof = false;
    let deadline = tokio::time::Instant::now() + limit;
    let waited = tokio::time::timeout_at(deadline, async {
        loop {
            tokio::select! {
                n = pipe.read(&mut buf), if !eof => match n? {
                    0 => eof = true,
                    n => out.extend_from_slice(&buf[..n]),
                },
                status = child.wait() => return status,
            }
        }
    })
    .await;
    let timed_out = waited.is_err();
    if let Ok(status) = waited {
        status?;
    } else {
        if let Some(group) = group {
            let _ = rustix::process::kill_process_group(group, Signal::KILL);
        }
        child.wait().await?;
    }
    while !eof {
        match timeout(DRAIN, pipe.read(&mut buf)).await {
            Ok(n) => match n? {
                0 => eof = true,
                n => out.extend_from_slice(&buf[..n]),
            },
            Err(_) => break,
        }
    }
    Ok(Collected { out, timed_out })
}

struct Answer {
    names: Vec<String>,
    took: Duration,
}

/// Asks `shell` for its login environment. The throwaway terminal only gives the shell a session
/// of its own; its input is never written, so a read from it ends at the time limit.
async fn login_environment(shell: &str) -> Result<Answer, String> {
    let at = Instant::now();
    let (pty, pts) = pty_process::open().map_err(|e| e.to_string())?;
    let script = format!("printf '{MARKER}\\0'; env -0");
    let child = pty_process::Command::new(shell)
        .args(["-l", "-i", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn(pts)
        .map_err(|e| e.to_string())?;
    let got = collect(child, PROBE_LIMIT)
        .await
        .map_err(|e| e.to_string())?;
    drop(pty);
    if got.timed_out {
        return Err(format!("no answer within {PROBE_LIMIT:?}"));
    }
    let text = String::from_utf8_lossy(&got.out);
    let (_, env) = text
        .split_once(&format!("{MARKER}\0"))
        .ok_or("no marker in the answer")?;
    let names = env
        .split('\0')
        .filter_map(|kv| Some(kv.split_once('=')?.0.to_owned()))
        .collect();
    Ok(Answer {
        names,
        took: at.elapsed(),
    })
}

#[tokio::main]
async fn main() -> ExitCode {
    let Ok(shell) = std::env::var("SHELL") else {
        eprintln!("SHELL is not set");
        return ExitCode::FAILURE;
    };
    match login_environment(&shell).await {
        Ok(answer) => {
            println!("answered in {} ms", answer.took.as_millis());
            for name in answer.names {
                println!("{name}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("{e}");
            ExitCode::FAILURE
        }
    }
}
