//! The one place git starts: the arguments and environment every command gets, a buffered run and
//! a run read while it goes.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_process::stream::{self, Exited};
use kira_process::tool::TailBuffer;
use kira_process::user_env::UserEnv;
use kira_process::{Env, Group, Kill, Options, Sink, Stdin, own_env};
use kira_service::{BoxFuture, Ctx};
use kira_svc_oplog::{Op, Origin};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite};
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::errors::{ErrorKind, RunError};

/// From SIGTERM to SIGKILL, and how long output is read after the exit.
const GRACE: Duration = Duration::from_secs(2);
/// Retained stderr is a hook's or a remote's text and lands in errors.
const MAX_STDERR: usize = 1 << 20;
const STDERR_TRUNCATED: &[u8] = "\n…[stderr truncated]".as_bytes();

/// `-c` options first on every spawn: plain UTF-8 paths and logs, no colour, no PGP blocks, the
/// diff lines the parsers expect, and never a repository's own fsmonitor command, which an agent
/// that can write a worktree's config would set to run outside its sandbox.
const CONFIG: [&str; 8] = [
    "core.quotepath=false",
    "core.precomposeunicode=true",
    "color.ui=false",
    "color.diff=false",
    "log.showSignature=false",
    "i18n.logOutputEncoding=UTF-8",
    "diff.suppressBlankEmpty=false",
    "core.fsmonitor=false",
];

/// No prompt, no lock of a read, no pager, no editor that would block a `--continue`, and the
/// English stderr that errors are classified by.
const HYGIENE: [(&str, &str); 5] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_PAGER", "cat"),
    ("GIT_EDITOR", "true"),
    ("LC_ALL", "C"),
];

/// Inherited, these point a spawn away from its folder; an empty value does not unset them.
const REDIRECTS: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

/// Receives each chunk of stderr before it is kept. It must not block.
pub type OnStderr = stream::Stderr;

/// What a run is part of: its cancel, the operation it is a step of, and who asked.
#[derive(Clone)]
pub struct Call {
    pub ctx: Ctx,
    pub op: Option<Arc<Op>>,
    pub origin: Option<Origin>,
}

impl Call {
    pub fn new(ctx: Ctx) -> Self {
        Self {
            ctx,
            op: None,
            origin: None,
        }
    }
}

/// One git command. `args` holds no "git" and no shell runs, so a ref or path cannot add words.
#[derive(Default)]
pub struct Spec {
    pub dir: Option<PathBuf>,
    pub args: Vec<OsString>,
    /// Adds `--no-optional-locks`, so a read never trips a write's lock. Never set for a write.
    pub read_only: bool,
    /// Set after the hygiene variables, so it wins.
    pub env: Env,
    pub on_stderr: Option<OnStderr>,
    /// A session of its own, without a terminal: an ssh prompt or a merge driver would hang.
    pub session: bool,
    /// Exit codes that answer a question; the operation log records them ok.
    pub ok_exits: Vec<i32>,
    /// Keeps only the last bytes of stdout of a buffered run.
    pub stdout_tail: Option<usize>,
}

/// Whether a started process takes input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Closed,
    Piped,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// Empty for a started process, whose stdout its reader has.
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// -1 when a signal ended the process.
    pub code: i32,
    pub stdout_truncated: bool,
}

/// The spawn seam. A host runs git elsewhere behind the same two methods.
pub trait Runner: Send + Sync {
    /// Runs to the end with everything captured. An exit code other than 0 is no error here.
    fn run<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>>;

    /// Starts and returns; the process is stopped when `call` is cancelled or the result dropped.
    fn start<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
        input: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>>;
}

pub type Reader = Box<dyn AsyncRead + Send + Unpin>;
pub type Writer = Box<dyn AsyncWrite + Send + Unpin>;

/// The end of a started process.
pub trait End: Send {
    /// Waits for the exit; stderr is complete then. Every call answers the same.
    fn wait(&mut self) -> BoxFuture<'_, Result<Output, RunError>>;
    /// SIGTERM, then SIGKILL after 2 s, then waits. Nothing for one that ended.
    fn close(&mut self) -> BoxFuture<'_, ()>;
}

/// One running git. Dropping it stops the process.
pub struct Process {
    stdout: Option<Reader>,
    stdin: Option<Writer>,
    end: Box<dyn End>,
}

impl Process {
    pub fn new(stdout: Reader, stdin: Option<Writer>, end: Box<dyn End>) -> Self {
        Self {
            stdout: Some(stdout),
            stdin,
            end,
        }
    }

    /// Bytes of stdout, 0 at its end.
    pub async fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        match &mut self.stdout {
            Some(stdout) => stdout.read(into).await,
            None => Ok(0),
        }
    }

    /// The input of a process started with [`Input::Piped`]; drop it to end the input.
    pub fn take_stdin(&mut self) -> Option<Writer> {
        self.stdin.take()
    }

    /// For a caller that buffers, or reads while it writes. [`Process::read`] reads nothing after.
    pub fn take_stdout(&mut self) -> Option<Reader> {
        self.stdout.take()
    }

    pub async fn wait(&mut self) -> Result<Output, RunError> {
        self.end.wait().await
    }

    /// Drops the pipes and stops the process.
    pub async fn close(&mut self) {
        self.stdout = None;
        self.stdin = None;
        self.end.close().await;
    }

    /// The same process with its end replaced, for a runner that watches another.
    pub(crate) fn map_end(self, wrap: impl FnOnce(Box<dyn End>) -> Box<dyn End>) -> Self {
        Self {
            end: wrap(self.end),
            ..self
        }
    }
}

/// The full argument list of `spec`, for a runner that starts git on another machine.
pub fn host_argv(spec: &Spec) -> Vec<OsString> {
    let mut argv = Vec::with_capacity(2 * CONFIG.len() + spec.args.len() + 2);
    for pair in CONFIG {
        argv.extend(["-c".into(), pair.into()]);
    }
    argv.push("--no-pager".into());
    if spec.read_only {
        argv.push("--no-optional-locks".into());
    }
    argv.extend(spec.args.iter().cloned());
    argv
}

/// `base` without the redirects, then the hygiene variables, then `extra`, which wins.
fn build_env(mut base: Env, extra: Env) -> Env {
    base.retain(|(name, _)| !REDIRECTS.iter().any(|redirect| name == redirect));
    base.extend(HYGIENE.map(|(name, value)| (name.into(), value.into())));
    base.extend(extra);
    base
}

/// Runs the user's git on this machine. With a [`UserEnv`] hooks see the login shell's
/// environment.
#[derive(Clone, Default)]
pub struct UserRunner {
    env: Option<Arc<UserEnv>>,
}

impl UserRunner {
    /// This process's environment as it is.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_env(env: Arc<UserEnv>) -> Self {
        Self { env: Some(env) }
    }

    /// A write waits for the login shell, as it runs hooks; a read takes what is there.
    async fn base_env(&self, read_only: bool) -> Env {
        match &self.env {
            None => own_env(),
            Some(env) if read_only => env.current(),
            Some(env) => env.env().await,
        }
    }

    /// What both kinds of run check and build first.
    async fn prepare(
        &self,
        call: &Call,
        git: &Path,
        spec: &mut Spec,
    ) -> Result<(Vec<OsString>, Env, Group), RunError> {
        if let Some(dir) = &spec.dir
            && matches!(dir.metadata(), Err(error) if error.kind() == io::ErrorKind::NotFound)
        {
            return Err(RunError::dir_missing(&spec.args));
        }
        let base = tokio::select! {
            biased;
            () = call.ctx.cancelled() => return Err(RunError::cancelled(&spec.args)),
            base = self.base_env(spec.read_only) => base,
        };
        let mut argv = vec![git.as_os_str().to_owned()];
        argv.extend(host_argv(spec));
        let env = build_env(base, std::mem::take(&mut spec.env));
        let group = if spec.session {
            Group::Session
        } else {
            Group::Group
        };
        Ok((argv, env, group))
    }

    async fn run_buffered(
        &self,
        call: &Call,
        git: &Path,
        mut spec: Spec,
    ) -> Result<Output, RunError> {
        let (argv, env, group) = self.prepare(call, git, &mut spec).await?;
        let mut stdout = Vec::new();
        let mut tail = spec.stdout_tail.map(TailBuffer::new);
        let mut stderr = Bounded::default();
        let mut on_stderr = spec.on_stderr.take();
        let mut keep_out = |bytes: &[u8]| match &mut tail {
            Some(tail) => tail.write(bytes),
            None => stdout.extend_from_slice(bytes),
        };
        let mut keep_err = |bytes: &[u8]| {
            if let Some(tee) = &mut on_stderr {
                tee(bytes);
            }
            stderr.write(bytes);
        };
        let options = Options {
            dir: spec.dir.as_deref(),
            env,
            group,
            stdin: Stdin::Null,
            stdout: Sink::Each(&mut keep_out),
            stderr: Sink::Each(&mut keep_err),
            timeout: None,
            grace: GRACE,
            kill: Kill::Term,
            on_start: None,
        };
        let cancel = CancellationToken::new();
        let ran = {
            let mut running = std::pin::pin!(kira_process::run(&cancel, &argv, options));
            tokio::select! {
                exit = &mut running => exit,
                () = call.ctx.cancelled() => {
                    cancel.cancel();
                    running.await
                }
            }
        };
        let exit = match ran {
            Ok(exit) => exit,
            Err(_) if call.ctx.is_cancelled() => return Err(RunError::cancelled(&spec.args)),
            Err(error) => return Err(RunError::new(ErrorKind::Unknown, &spec.args, Some(error))),
        };
        let (stdout, stdout_truncated) = match tail {
            Some(tail) => tail.finish(),
            None => (stdout, false),
        };
        Ok(Output {
            stdout,
            stderr: stderr.bytes,
            code: exit.code,
            stdout_truncated,
        })
    }

    async fn start_streaming(
        &self,
        call: &Call,
        git: &Path,
        mut spec: Spec,
        input: Input,
    ) -> Result<Process, RunError> {
        let (argv, env, group) = self.prepare(call, git, &mut spec).await?;
        if call.ctx.is_cancelled() {
            return Err(RunError::cancelled(&spec.args));
        }
        let stderr = Arc::new(Mutex::new(Bounded::default()));
        let keep = stderr.clone();
        let mut on_stderr = spec.on_stderr.take();
        let process = stream::Spec {
            argv,
            env,
            dir: spec.dir.take(),
            group,
            timeout: None,
            grace: GRACE,
            kill: Kill::Term,
            stderr: Some(Box::new(move |bytes| {
                if let Some(tee) = &mut on_stderr {
                    tee(bytes);
                }
                kira_base::sync::lock(&keep).write(bytes);
            })),
        };
        let cancel = CancellationToken::new();
        let (pipes, exited, mut driver) = stream::start(cancel.clone(), process)
            .await
            .map_err(|error| RunError::new(ErrorKind::Unknown, &spec.args, Some(error)))?;
        let (ctx, stop) = (call.ctx.clone(), cancel.clone());
        call.ctx.spawn("git process", async move {
            tokio::select! {
                () = &mut driver => return Ok(()),
                () = ctx.cancelled() => stop.cancel(),
            }
            driver.await;
            Ok(())
        });
        let (stdout, stdin) = pipes.into_split();
        let stdin = match input {
            Input::Piped => stdin.map(|stdin| Box::new(stdin) as Writer),
            Input::Closed => None,
        };
        let end = Child {
            exited: Some(exited),
            ended: None,
            stderr,
            args: spec.args,
            stop: cancel.clone(),
            _kill: cancel.drop_guard(),
        };
        Ok(Process::new(Box::new(stdout), stdin, Box::new(end)))
    }
}

impl Runner for UserRunner {
    fn run<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>> {
        Box::pin(self.run_buffered(call, git, spec))
    }

    fn start<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
        input: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>> {
        Box::pin(self.start_streaming(call, git, spec, input))
    }
}

/// The first [`MAX_STDERR`] bytes, then the mark.
#[derive(Default)]
struct Bounded {
    bytes: Vec<u8>,
    full: bool,
}

impl Bounded {
    fn write(&mut self, chunk: &[u8]) {
        if self.full {
            return;
        }
        let room = MAX_STDERR - self.bytes.len();
        self.bytes
            .extend_from_slice(&chunk[..chunk.len().min(room)]);
        if chunk.len() > room {
            self.bytes.extend_from_slice(STDERR_TRUNCATED);
            self.full = true;
        }
    }
}

/// The end of a process of this machine.
struct Child {
    exited: Option<Exited>,
    ended: Option<Result<i32, (io::ErrorKind, String)>>,
    stderr: Arc<Mutex<Bounded>>,
    args: Vec<OsString>,
    stop: CancellationToken,
    _kill: DropGuard,
}

impl Child {
    async fn ended(&mut self) -> Result<i32, (io::ErrorKind, String)> {
        if let Some(exited) = &mut self.exited {
            let ran: io::Result<i32> = match Pin::new(exited).await {
                Ok(exit) => exit.map(|exit| exit.code),
                Err(_) => Err(io::Error::other("the process driver was dropped")),
            };
            self.ended = Some(ran.map_err(|error| (error.kind(), error.to_string())));
            self.exited = None;
        }
        self.ended
            .clone()
            .unwrap_or_else(|| Err((io::ErrorKind::Other, "the process was not waited".into())))
    }
}

impl End for Child {
    fn wait(&mut self) -> BoxFuture<'_, Result<Output, RunError>> {
        Box::pin(async {
            match self.ended().await {
                Ok(code) => Ok(Output {
                    stderr: kira_base::sync::lock(&self.stderr).bytes.clone(),
                    code,
                    ..Output::default()
                }),
                Err((kind, text)) => Err(RunError::new(
                    ErrorKind::Unknown,
                    &self.args,
                    Some(io::Error::new(kind, text)),
                )),
            }
        })
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async {
            self.stop.cancel();
            // The outcome of a process told to go is of no use.
            self.ended().await.ok();
        })
    }
}

/// `runner` with `GIT_COMMON_DIR` on every spawn, so a rewritten `commondir` or `.git` file of a
/// worktree an agent can write never leads Kira's git to another config. The spec's own wins.
pub fn pin_common_dir(runner: Arc<dyn Runner>, common_dir: PathBuf) -> Arc<dyn Runner> {
    Arc::new(Pinned {
        inner: runner,
        common_dir,
    })
}

struct Pinned {
    inner: Arc<dyn Runner>,
    common_dir: PathBuf,
}

impl Pinned {
    fn pin(&self, mut spec: Spec) -> Spec {
        spec.env
            .insert(0, ("GIT_COMMON_DIR".into(), self.common_dir.clone().into()));
        spec
    }
}

impl Runner for Pinned {
    fn run<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>> {
        self.inner.run(call, git, self.pin(spec))
    }

    fn start<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
        input: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>> {
        self.inner.start(call, git, self.pin(spec), input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Env {
        pairs
            .iter()
            .map(|(name, value)| ((*name).into(), (*value).into()))
            .collect()
    }

    const HYGIENIC: [(&str, &str); 5] = HYGIENE;

    #[test]
    fn build_env_appends_hygiene_onto_base() {
        let base = env(&[("PATH", "/usr/bin"), ("HOME", "/home/kira")]);
        let mut want = base.clone();
        want.extend(env(&HYGIENIC));
        assert_eq!(build_env(base, Env::new()), want);
    }

    #[test]
    fn build_env_extra_wins_over_hygiene_on_a_duplicate_key() {
        let got = build_env(env(&[("PATH", "/usr/bin")]), env(&[("GIT_EDITOR", "nano")]));
        assert_eq!(got.first(), env(&[("PATH", "/usr/bin")]).first());
        assert_eq!(got.last(), env(&[("GIT_EDITOR", "nano")]).last());
        assert_eq!(got.len(), 2 + HYGIENIC.len());
    }

    #[test]
    fn build_env_strips_git_redirect_keys() {
        let base = env(&[
            ("PATH", "/usr/bin"),
            ("GIT_DIR", "/some/other/repo/.git"),
            ("GIT_WORK_TREE", "/some/other/repo"),
            ("GIT_INDEX_FILE", "/tmp/evil.index"),
            ("GIT_OBJECT_DIRECTORY", "/tmp/evil-objects"),
            ("GIT_COMMON_DIR", "/tmp/evil-common"),
            ("GIT_NAMESPACE", "evil"),
            ("HOME", "/home/kira"),
        ]);
        let mut want = env(&[("PATH", "/usr/bin"), ("HOME", "/home/kira")]);
        want.extend(env(&HYGIENIC));
        assert_eq!(build_env(base, Env::new()), want);
    }

    fn argv(args: &[&str], read_only: bool) -> Vec<String> {
        let spec = Spec {
            args: args.iter().map(OsString::from).collect(),
            read_only,
            ..Spec::default()
        };
        host_argv(&spec)
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn with_config(rest: &[&str]) -> Vec<String> {
        CONFIG
            .iter()
            .flat_map(|pair| ["-c", pair])
            .chain(rest.iter().copied())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn build_argv_config_overrides_then_no_pager_first() {
        assert_eq!(
            argv(&["status"], false),
            with_config(&["--no-pager", "status"])
        );
    }

    #[test]
    fn build_argv_read_only_adds_no_optional_locks() {
        assert_eq!(
            argv(&["log"], true),
            with_config(&["--no-pager", "--no-optional-locks", "log"])
        );
    }

    #[test]
    fn build_argv_write_omits_no_optional_locks() {
        assert!(!argv(&["commit"], false).contains(&"--no-optional-locks".to_owned()));
    }
}
