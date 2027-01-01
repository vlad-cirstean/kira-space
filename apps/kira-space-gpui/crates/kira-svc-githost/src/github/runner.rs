//! The spawn seam of `gh`: every call is short and buffered.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_process::run::{Env, Group, Kill, Options, Sink, Stdin, own_env, run};
use tokio_util::sync::CancellationToken;

/// Retained output; 64 MiB of stdout fits the open list's worst case.
pub(super) const MAX_STDOUT: usize = 64 << 20;
pub(super) const MAX_STDERR: usize = 1 << 20;
/// From SIGTERM to SIGKILL, and the drain after the exit.
const GRACE: Duration = Duration::from_secs(2);

/// Appended last, so it wins: no prompt, pager, ANSI, update check or `GH_REPO`. No credential
/// name is set.
const HYGIENE: [(&str, &str); 9] = [
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("GH_PAGER", ""),
    ("PAGER", "cat"),
    ("NO_COLOR", "1"),
    ("CLICOLOR", "0"),
    ("GH_REPO", ""),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("LC_ALL", "C"),
];

fn build_env(mut base: Env) -> Env {
    base.extend(HYGIENE.map(|(name, value)| (name.into(), value.into())));
    base
}

#[derive(Debug, Default, Clone)]
pub struct RunOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: i32,
    /// Stdout went over the cap: a mark, not an error.
    pub truncated: bool,
}

/// A deadline or a cancel is never folded into an exit code.
#[derive(Debug)]
pub enum RunError {
    Timeout,
    Cancelled,
    Start(io::Error),
}

pub trait Runner: Send + Sync {
    fn run<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        path: &'a Path,
        args: &'a [String],
        timeout: Duration,
    ) -> BoxFuture<'a, Result<RunOutput, RunError>>;
}

/// Keeps at most `max` bytes and records the overflow. The pipe stays open, as closing it would
/// SIGPIPE `gh`.
fn keep(kept: &mut Vec<u8>, max: usize, over: &mut bool, bytes: &[u8]) {
    let room = max.saturating_sub(kept.len());
    *over |= bytes.len() > room;
    kept.extend_from_slice(&bytes[..bytes.len().min(room)]);
}

pub struct ExecRunner {
    max_stdout: usize,
}

impl Default for ExecRunner {
    fn default() -> Self {
        Self {
            max_stdout: MAX_STDOUT,
        }
    }
}

impl ExecRunner {
    pub fn with_max_stdout(max_stdout: usize) -> Self {
        Self { max_stdout }
    }
}

impl Runner for ExecRunner {
    fn run<'a>(
        &'a self,
        cancel: &'a CancellationToken,
        path: &'a Path,
        args: &'a [String],
        timeout: Duration,
    ) -> BoxFuture<'a, Result<RunOutput, RunError>> {
        Box::pin(async move {
            let argv: Vec<OsString> = std::iter::once(path.as_os_str().to_owned())
                .chain(args.iter().map(OsString::from))
                .collect();
            let mut out = RunOutput::default();
            let (mut stderr_over, max_stdout) = (false, self.max_stdout);
            let mut on_out = |bytes: &[u8]| {
                keep(&mut out.stdout, max_stdout, &mut out.truncated, bytes);
            };
            let mut on_err = |bytes: &[u8]| {
                keep(&mut out.stderr, MAX_STDERR, &mut stderr_over, bytes);
            };
            let options = Options {
                dir: None,
                env: build_env(own_env()),
                group: Group::Session,
                stdin: Stdin::Null,
                stdout: Sink::Each(&mut on_out),
                stderr: Sink::Each(&mut on_err),
                timeout: Some(timeout),
                grace: GRACE,
                kill: Kill::Term,
                on_start: None,
            };
            let exit = match run(cancel, &argv, options).await {
                Ok(exit) => exit,
                Err(_) if cancel.is_cancelled() => return Err(RunError::Cancelled),
                Err(error) => return Err(RunError::Start(error)),
            };
            if exit.timed_out {
                return Err(RunError::Timeout);
            }
            if exit.cancelled {
                return Err(RunError::Cancelled);
            }
            if exit.incomplete {
                // A process `gh` left held its output; a cut body fails the JSON decoding.
                tracing::warn!(scope = "githost", "gh output may be incomplete");
            }
            out.exit_code = exit.code;
            Ok(out)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hygiene_names_are_appended_to_the_environment() {
        let base: Env = vec![("PATH".into(), "/usr/bin".into())];
        let got = build_env(base.clone());
        assert_eq!(got[..1], base[..]);
        let added: Vec<_> = got[1..]
            .iter()
            .map(|(name, value)| (name.to_str().unwrap(), value.to_str().unwrap()))
            .collect();
        assert_eq!(added, HYGIENE);
    }

    #[test]
    fn no_credential_name_is_ever_set() {
        for (name, _) in HYGIENE {
            assert!(!name.contains("TOKEN"), "{name}");
        }
    }

    #[test]
    fn output_over_the_cap_is_cut_and_marked() {
        let (mut kept, mut over) = (Vec::new(), false);
        keep(&mut kept, 4, &mut over, b"01");
        assert!(!over);
        keep(&mut kept, 4, &mut over, b"23456789");
        keep(&mut kept, 4, &mut over, b"more");
        assert_eq!((kept.as_slice(), over), (b"0123".as_slice(), true));
    }
}
