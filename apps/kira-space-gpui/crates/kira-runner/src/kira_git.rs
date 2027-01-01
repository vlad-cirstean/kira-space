//! `kira-git`, for a worktree on a host that has no credentials: the daemon hands push, pull and
//! fetch to the user's desktop, or queues them while it is away.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::time::Duration;

use kira_process::{Group, Kill, Options as Run, Sink, Stdin, own_env, run as run_program};
use kira_runner_client::{Conn, Options, drive};
use kira_runner_proto::message::{EXIT_TEMP_FAIL, OP_FAILED, OP_FETCH, OP_PULL, OP_PUSH, RoutedOp};
use tokio_util::sync::CancellationToken;

use crate::bridge::daemon_socket;
use crate::signals::interruptible;
use crate::{FAILED, USAGE_CODE, complain, home, say};

const USAGE: &str = "usage: kira-git push [branch] | pull | fetch | status
  push [branch]  push the branch (default: the current one) to origin
  pull           fetch origin and fast-forward the current branch
  fetch          fetch origin
  status         queued and finished ops";
const STATUS: &str = "status";
const GIT_LIMIT: Duration = Duration::from_secs(30);
const GIT_GRACE: Duration = Duration::from_secs(1);

pub(crate) async fn run(args: Vec<String>, version: &str) -> u8 {
    let (command, rest) = match args.split_first() {
        Some((command, rest)) => (command.as_str(), rest),
        None => ("", args.as_slice()),
    };
    let most = match command {
        OP_PUSH => Some(1),
        OP_PULL | OP_FETCH | STATUS => Some(0),
        _ => None,
    };
    if most.is_none_or(|most| rest.len() > most) {
        complain(USAGE);
        return USAGE_CODE;
    }
    let done = async {
        let state = home::helper_state(version)?;
        interruptible(async |cancel| {
            let work = ask(&cancel, &state, command, rest);
            tokio::select! {
                () = cancel.cancelled() => Err(io::Error::other("context canceled")),
                done = work => done,
            }
        })
        .await?
    };
    match done.await {
        Ok(code) => code,
        Err(error) => {
            complain(format_args!("kira-git: {error}"));
            FAILED
        }
    }
}

async fn ask(
    cancel: &CancellationToken,
    state: &Path,
    command: &str,
    rest: &[String],
) -> io::Result<u8> {
    let options = Options {
        kira_version: "kira-git".to_owned(),
        ..Options::default()
    };
    let (conn, driver) = Conn::dial(cancel, &daemon_socket(state), options)
        .await
        .map_err(|error| {
            io::Error::other(format!("the runner daemon is not reachable: {error}"))
        })?;
    drive(driver, async move {
        let done = match command {
            STATUS => status(&conn).await,
            _ => route(cancel, &conn, command, rest).await,
        };
        conn.close();
        done
    })
    .await
}

async fn route(
    cancel: &CancellationToken,
    conn: &Conn,
    command: &str,
    rest: &[String],
) -> io::Result<u8> {
    let op = describe(cancel, command, rest).await?;
    let done = conn
        .routed_op(op, |line| say(&mut io::stdout(), line))
        .await
        .map_err(io::Error::other)?;
    if done.queued {
        let queued = format_args!("desktop offline, queued as op {}", done.op_id);
        say(&mut io::stdout(), queued);
        return Ok(u8::try_from(EXIT_TEMP_FAIL).unwrap_or(FAILED));
    }
    if done.code != 0 {
        complain(format_args!(
            "kira-git: {command} failed (op {})",
            done.op_id
        ));
    }
    Ok(u8::try_from(done.code).unwrap_or(FAILED))
}

/// Repository, worktree and branch of the worktree the command runs in.
async fn describe(
    cancel: &CancellationToken,
    command: &str,
    rest: &[String],
) -> io::Result<RoutedOp> {
    let cwd = std::env::current_dir()?;
    let dir = git(cancel, &cwd, &["rev-parse", "--show-toplevel"])
        .await
        .map_err(|error| io::Error::other(format!("not inside a git worktree: {error}")))?;
    let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let git_dir = git(cancel, &cwd, &common).await?;
    let repo = Path::new(&git_dir)
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.strip_suffix(".git").unwrap_or(name).to_owned())
        .unwrap_or_default();
    let branch = match (command, rest) {
        (OP_PUSH, [branch]) => branch.clone(),
        (OP_PUSH | OP_PULL, _) => git(cancel, &cwd, &["symbolic-ref", "--short", "-q", "HEAD"])
            .await
            .map_err(|_| io::Error::other("HEAD is detached: name a branch"))?,
        _ => String::new(),
    };
    let runner = std::env::current_exe()?
        .into_os_string()
        .into_string()
        .map_err(|_| io::Error::other("the runner's path is not text"))?;
    Ok(RoutedOp {
        op: command.to_owned(),
        repo,
        dir,
        git_dir,
        branch,
        runner,
        ..RoutedOp::default()
    })
}

/// The trimmed output of one `git` call in `dir`.
async fn git(cancel: &CancellationToken, dir: &Path, args: &[&str]) -> io::Result<String> {
    let argv: Vec<OsString> = std::iter::once("git")
        .chain(args.iter().copied())
        .map(OsString::from)
        .collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut keep_out = |bytes: &[u8]| out.extend_from_slice(bytes);
    let mut keep_err = |bytes: &[u8]| err.extend_from_slice(bytes);
    let options = Run {
        dir: Some(dir),
        env: own_env(),
        group: Group::Session,
        stdin: Stdin::Null,
        stdout: Sink::Each(&mut keep_out),
        stderr: Sink::Each(&mut keep_err),
        timeout: Some(GIT_LIMIT),
        grace: GIT_GRACE,
        kill: Kill::Term,
        on_start: None,
    };
    let exit = run_program(cancel, &argv, options).await?;
    if exit.code != 0 {
        let said = String::from_utf8_lossy(&err);
        let command = args.first().copied().unwrap_or_default();
        return Err(io::Error::other(format!("git {command}: {}", said.trim())));
    }
    Ok(String::from_utf8_lossy(&out).trim().to_owned())
}

async fn status(conn: &Conn) -> io::Result<u8> {
    let ops = conn.op_status().await.map_err(io::Error::other)?;
    let out = &mut io::stdout();
    if ops.is_empty() {
        say(out, "no ops");
        return Ok(0);
    }
    for op in ops {
        let name = match op.branch.as_str() {
            "" => op.op.clone(),
            branch => format!("{} {branch}", op.op),
        };
        let exit = match op.state.as_str() {
            OP_FAILED => format!(" (exit {})", op.code),
            _ => String::new(),
        };
        say(
            out,
            format_args!("op {} {name} ({}): {}{exit}", op.op_id, op.repo, op.state),
        );
        for line in &op.lines {
            say(out, format_args!("  {line}"));
        }
    }
    Ok(0)
}
