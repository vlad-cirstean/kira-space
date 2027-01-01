//! One start at a time, and a child on three pipes that its caller supervises.
//!
//! A descriptor opened for one child and not yet marked close-on-exec reaches a child started
//! meanwhile, which then holds a pipe or terminal open. So every start of this crate, and every
//! opening of a pipe or terminal for one, holds one process-wide lock. It is never held across
//! an await.

use std::any::Any;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Mutex, MutexGuard};

use process_wrap::tokio::{CommandWrap, ProcessSession};
use rustix::process::Pid;
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};

use crate::locate::program_path;
use crate::run::Env;

static STARTING: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> MutexGuard<'static, ()> {
    kira_base::sync::lock(&STARTING)
}

/// A child on pipes, in a session of its own. Nothing signals or reaps it but the caller.
pub struct Piped {
    /// Also the id of its process group.
    pub pid: Pid,
    pub child: Child,
    pub stdin: ChildStdin,
    pub stdout: ChildStdout,
    pub stderr: ChildStderr,
}

/// The command of `argv` with exactly `env`, dying with the thread that starts it
/// ([`kira_os::child::die_with_parent`], so see there before choosing that thread).
pub(crate) fn owned_command(
    argv: &[OsString],
    env: Env,
    dir: Option<&Path>,
) -> io::Result<Command> {
    let Some((program, args)) = argv.split_first() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty argv"));
    };
    let found = program_path(program)?;
    let mut command = Command::new(
        found
            .as_deref()
            .map_or(program.as_os_str(), Path::as_os_str),
    );
    if found.is_some() {
        command.arg0(program);
    }
    command.args(args).env_clear().envs(env);
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    kira_os::child::die_with_parent(command.as_std_mut());
    Ok(command)
}

pub(crate) fn pid_of(child: &Child) -> io::Result<Pid> {
    child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw)
        .ok_or_else(|| io::Error::other("the child has no pid"))
}

/// Starts `argv` on pipes, in a session of its own. On Linux the child dies with the calling
/// thread. Needs a tokio runtime.
pub fn piped(argv: &[OsString], env: Env, dir: Option<&Path>) -> io::Result<Piped> {
    let mut command = owned_command(argv, env, dir)?;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut wrapped = CommandWrap::from(command);
    wrapped.wrap(ProcessSession);
    // The leader alone: the wrapper's `wait` would reap the whole group.
    let child: Box<dyn Any> = {
        let _starting = lock();
        wrapped.spawn()?.into_inner()
    };
    let mut child = *child
        .downcast::<Child>()
        .map_err(|_| io::Error::other("the session wrapper holds no child"))?;
    let missing = || io::Error::other("the child has no pipe");
    Ok(Piped {
        pid: pid_of(&child)?,
        stdin: child.stdin.take().ok_or_else(missing)?,
        stdout: child.stdout.take().ok_or_else(missing)?,
        stderr: child.stderr.take().ok_or_else(missing)?,
        child,
    })
}
