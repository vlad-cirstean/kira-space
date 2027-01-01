//! Real git under a home of its own, and scripted stand-ins for the runner.

// Each suite uses its own part, and `allow-expect-in-tests` does not reach a test's helpers.
#![allow(dead_code, clippy::expect_used)]

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use kira_process::Env;
use kira_service::{BoxFuture, Ctx, testkit};
use kira_svc_gitclient::{
    Call, End, Input, Output, Process, Reader, RunError, Runner, Spec, UserRunner, Writer,
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_util::sync::CancellationToken;

/// A context of a running backend; the backend goes with the value.
pub(crate) struct World {
    pub(crate) ctx: Ctx,
    _backend: Box<dyn std::any::Any>,
}

pub(crate) fn world() -> World {
    let (backend, ctx) = testkit::start(Vec::new()).expect("backend");
    World {
        ctx,
        _backend: Box::new(backend),
    }
}

impl World {
    pub(crate) fn call(&self) -> Call {
        Call::new(self.ctx.clone())
    }

    /// A call and the way to cancel it.
    pub(crate) fn cancellable(&self) -> (Call, CancellationToken) {
        let (ctx, cancel) = self.ctx.cancellable();
        (Call::new(ctx), cancel)
    }
}

pub(crate) fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

/// A temp folder holding a home without config and whatever a test makes.
pub(crate) struct Sandbox {
    pub(crate) dir: tempfile::TempDir,
}

impl Sandbox {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp folder");
        std::fs::create_dir(dir.path().join("home")).expect("home");
        Self { dir }
    }

    /// The resolved path, as git prints it.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir
            .path()
            .canonicalize()
            .expect("temp path")
            .join(name)
    }

    pub(crate) fn env(&self) -> Env {
        let home = self.path("home");
        [
            ("HOME", home.clone().into_os_string()),
            ("GIT_CONFIG_GLOBAL", home.join("gitconfig").into_os_string()),
            ("GIT_CONFIG_NOSYSTEM", "1".into()),
            ("GIT_AUTHOR_NAME", "Test".into()),
            ("GIT_AUTHOR_EMAIL", "test@example.com".into()),
            ("GIT_COMMITTER_NAME", "Test".into()),
            ("GIT_COMMITTER_EMAIL", "test@example.com".into()),
        ]
        .map(|(name, value)| (OsString::from(name), value))
        .to_vec()
    }

    /// Runs git for the fixture itself, and gives its stdout trimmed.
    pub(crate) fn git(&self, dir: &Path, list: &[&str]) -> String {
        let output = Command::new("git")
            .args(list)
            .current_dir(dir)
            .envs(self.env())
            .output()
            .expect("git");
        assert!(
            output.status.success(),
            "git {list:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    pub(crate) fn init(&self, name: &str) -> PathBuf {
        let dir = self.path(name);
        std::fs::create_dir(&dir).expect("repo folder");
        self.git(&dir, &["init", "-q", "-b", "main"]);
        dir
    }

    /// Writes `name` and commits it.
    pub(crate) fn commit(&self, dir: &Path, name: &str, content: &[u8], message: &str) {
        std::fs::write(dir.join(name), content).expect("write");
        self.git(dir, &["add", "-A"]);
        self.git(dir, &["commit", "-q", "-m", message]);
    }

    /// A script posing as git.
    pub(crate) fn shim(&self, body: &str) -> PathBuf {
        let path = self.path("shim-git");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("shim");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        path
    }

    /// The real runner, kept inside this sandbox.
    pub(crate) fn runner(&self) -> Arc<Spy> {
        Spy::new(Box::new(Isolated {
            inner: UserRunner::new(),
            env: self.env(),
        }))
    }
}

struct Isolated {
    inner: UserRunner,
    env: Env,
}

impl Isolated {
    fn isolate(&self, mut spec: Spec) -> Spec {
        spec.env.splice(0..0, self.env.clone());
        spec
    }
}

impl Runner for Isolated {
    fn run<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>> {
        self.inner.run(call, git, self.isolate(spec))
    }

    fn start<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
        input: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>> {
        self.inner.start(call, git, self.isolate(spec), input)
    }
}

/// Records what reaches `inner`.
pub(crate) struct Spy {
    inner: Box<dyn Runner>,
    seen: Mutex<Vec<Vec<String>>>,
}

impl Spy {
    pub(crate) fn new(inner: Box<dyn Runner>) -> Arc<Self> {
        Arc::new(Self {
            inner,
            seen: Mutex::default(),
        })
    }

    fn note(&self, spec: &Spec) {
        let line = spec
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        self.seen.lock().expect("seen").push(line);
    }

    /// How many runs started with `first`, or held it anywhere.
    pub(crate) fn count(&self, word: &str) -> usize {
        let seen = self.seen.lock().expect("seen");
        seen.iter()
            .filter(|args| args.iter().any(|arg| arg == word))
            .count()
    }
}

impl Runner for Spy {
    fn run<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>> {
        self.note(&spec);
        self.inner.run(call, git, spec)
    }

    fn start<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
        input: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>> {
        self.note(&spec);
        self.inner.start(call, git, spec, input)
    }
}

/// The stdout of a scripted process.
pub(crate) enum Stdout {
    Bytes(Vec<u8>),
    /// Never answers.
    Stall,
    Broken,
}

struct Scripted {
    stdout: Stdout,
    at: usize,
}

impl AsyncRead for Scripted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        match &this.stdout {
            Stdout::Bytes(bytes) => {
                let take = buf.remaining().min(bytes.len() - this.at);
                buf.put_slice(&bytes[this.at..this.at + take]);
                this.at += take;
                Poll::Ready(Ok(()))
            }
            // The select that reads it has other branches, which wake the task.
            Stdout::Stall => Poll::Pending,
            Stdout::Broken => Poll::Ready(Err(io::Error::other("simulated read failure"))),
        }
    }
}

/// An input that takes everything, or nothing ever.
struct Sink {
    stuck: bool,
}

impl AsyncWrite for Sink {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.stuck {
            Poll::Pending
        } else {
            Poll::Ready(Ok(bytes.len()))
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

struct Ended {
    closed: Arc<Mutex<usize>>,
}

impl End for Ended {
    fn wait(&mut self) -> BoxFuture<'_, Result<Output, RunError>> {
        Box::pin(async { Ok(Output::default()) })
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        *self.closed.lock().expect("closed") += 1;
        Box::pin(async {})
    }
}

/// Starts the scripted processes in order, then fails; a run answers empty.
#[derive(Default)]
pub(crate) struct Fake {
    processes: Mutex<VecDeque<(Stdout, bool)>>,
    pub(crate) starts: Mutex<usize>,
    pub(crate) closed: Arc<Mutex<usize>>,
}

impl Fake {
    pub(crate) fn with(processes: impl IntoIterator<Item = Stdout>) -> Arc<Self> {
        Self::script(processes.into_iter().map(|stdout| (stdout, false)))
    }

    /// `true` for a process whose input never takes a byte.
    pub(crate) fn script(processes: impl IntoIterator<Item = (Stdout, bool)>) -> Arc<Self> {
        Arc::new(Self {
            processes: Mutex::new(processes.into_iter().collect()),
            ..Self::default()
        })
    }

    pub(crate) fn starts(&self) -> usize {
        *self.starts.lock().expect("starts")
    }
}

impl Runner for Fake {
    fn run<'a>(
        &'a self,
        _: &'a Call,
        _: &'a Path,
        _: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>> {
        Box::pin(async { Ok(Output::default()) })
    }

    fn start<'a>(
        &'a self,
        _: &'a Call,
        _: &'a Path,
        spec: Spec,
        _: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>> {
        Box::pin(async move {
            *self.starts.lock().expect("starts") += 1;
            let next = self.processes.lock().expect("processes").pop_front();
            let Some((stdout, stuck)) = next else {
                let cause = io::Error::other("simulated: git is permanently broken");
                return Err(RunError::new(
                    kira_svc_gitclient::ErrorKind::Unknown,
                    &spec.args,
                    Some(cause),
                ));
            };
            let stdout: Reader = Box::new(Scripted { stdout, at: 0 });
            let stdin: Writer = Box::new(Sink { stuck });
            let end = Ended {
                closed: self.closed.clone(),
            };
            Ok(Process::new(stdout, Some(stdin), Box::new(end)))
        })
    }
}
