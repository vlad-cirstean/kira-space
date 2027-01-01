//! Git on the host: one-off runs the desktop asks for. The host holds no credential helper, so a
//! command that needs a login fails fast.

use std::path::Path;
use std::time::Duration;

use kira_process::{Env, Group, Kill, Options, Sink, Stdin, run};
use kira_runner_client::{LINK_GIT_ENV, refuse};
use kira_runner_proto::message::{
    CODE_BAD_REQUEST, GitExec, GitResult, MAX_GIT_STDERR, MAX_GIT_STDIN, MAX_GIT_STDOUT,
};
use kira_runner_proto::write_frame;
use tokio::io::AsyncWrite;
use tokio_util::sync::CancellationToken;

use crate::config::ChildEnv;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const MAX_TIMEOUT: Duration = Duration::from_secs(60 * 60);
pub(crate) const GRACE: Duration = Duration::from_secs(2);

/// On top of [`LINK_GIT_ENV`], for every git the daemon starts.
const HOST_ENV: [(&str, &str); 3] = [
    ("GIT_PAGER", "cat"),
    ("GIT_EDITOR", "true"),
    ("GIT_OPTIONAL_LOCKS", "0"),
];

/// `base`, then what every git of the host runs with.
pub(crate) fn host_env(mut base: Env) -> Env {
    base.extend(
        LINK_GIT_ENV
            .iter()
            .chain(&HOST_ENV)
            .map(|(key, value)| (key.into(), value.into())),
    );
    base
}

/// A name the caller may set: `GIT_` and up to 60 of `A-Z0-9_`.
fn is_git_name(name: &str) -> bool {
    name.strip_prefix("GIT_").is_some_and(|rest| {
        (1..=60).contains(&rest.len())
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

/// Output kept up to a limit. The rest is read and dropped, so a chatty git is never cut off.
pub(crate) struct Bounded {
    pub(crate) kept: Vec<u8>,
    limit: usize,
    over: bool,
}

impl Bounded {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            kept: Vec::new(),
            limit,
            over: false,
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) {
        let room = self.limit - self.kept.len();
        self.over |= bytes.len() > room;
        self.kept.extend_from_slice(&bytes[..bytes.len().min(room)]);
    }
}

/// Runs `git <args>`. The error is the caller's fault or a git that did not start; it may name
/// paths, so it goes to the caller and into no log.
pub(crate) async fn execute(
    env: Env,
    request: &GitExec,
    stop: &CancellationToken,
) -> Result<GitResult, String> {
    if request.args.is_empty() {
        return Err("git: no arguments".into());
    }
    let dir = Path::new(&request.dir);
    if !dir.is_absolute() {
        return Err("git: dir must be absolute".into());
    }
    if !tokio::fs::metadata(dir)
        .await
        .is_ok_and(|meta| meta.is_dir())
    {
        return Err(format!("git: {} is not a directory", request.dir));
    }
    if request.stdin.len() > MAX_GIT_STDIN {
        return Err("git: stdin too large".into());
    }
    let mut env = host_env(env);
    for entry in &request.env {
        let pair = entry.split_once('=').filter(|(name, _)| is_git_name(name));
        let Some((name, value)) = pair else {
            // Never the value: this text reaches the desktop. Without `=` it may be all value.
            let name = entry.split_once('=').map_or("?", |(name, _)| name);
            return Err(format!("env {name:?} is not a GIT_ variable"));
        };
        env.push((name.into(), value.into()));
    }
    let timeout = match u64::try_from(request.timeout_ms) {
        Ok(millis @ 1..) => Duration::from_millis(millis).min(MAX_TIMEOUT),
        _ => DEFAULT_TIMEOUT,
    };
    let argv: Vec<_> = ["git", "--no-pager"]
        .into_iter()
        .chain(request.args.iter().map(String::as_str))
        .map(Into::into)
        .collect();
    let mut stdout = Bounded::new(MAX_GIT_STDOUT);
    let mut stderr = Bounded::new(MAX_GIT_STDERR);
    let mut keep_out = |bytes: &[u8]| stdout.push(bytes);
    let mut keep_err = |bytes: &[u8]| stderr.push(bytes);
    let options = Options {
        dir: Some(dir),
        env,
        group: Group::Session,
        stdin: if request.stdin.is_empty() {
            Stdin::Null
        } else {
            Stdin::Bytes(&request.stdin)
        },
        stdout: Sink::Each(&mut keep_out),
        stderr: Sink::Each(&mut keep_err),
        timeout: Some(timeout),
        grace: GRACE,
        kill: Kill::Term,
        on_start: None,
    };
    let exit = run(stop, &argv, options)
        .await
        .map_err(|error| format!("git: {error}"))?;
    Ok(GitResult {
        code: exit.code.into(),
        truncated: stdout.over || stderr.over,
        stdout: stdout.kept,
        stderr: stderr.kept,
        timed_out: exit.timed_out,
        ..GitResult::default()
    })
}

/// Answers a `GitExec` stream.
pub async fn serve<S>(stream: &mut S, request: &GitExec, env: &ChildEnv, stop: &CancellationToken)
where
    S: AsyncWrite + Unpin + ?Sized,
{
    match execute(env.get().await, request, stop).await {
        // A peer that is gone needs no answer.
        Ok(result) => drop(write_frame(stream, &result.into()).await),
        Err(why) => drop(refuse(stream, CODE_BAD_REQUEST, why).await),
    }
}
