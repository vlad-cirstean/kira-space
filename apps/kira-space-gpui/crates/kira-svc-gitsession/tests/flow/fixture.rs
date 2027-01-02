use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_service::{BoxFuture, Ctx, SystemClock, testkit};
use kira_svc_gitclient::{Call, Runner, Spec, UserRunner};
use kira_svc_gitsession::{
    AppGit, Attached, Deps, EntryExtension, GitSettings, Hold, Registry, RepoEntry, RepoGit,
};
use kira_svc_oplog::Log;

pub(crate) const SOON: Duration = Duration::from_secs(10);

async fn git_in(ctx: &Ctx, runner: &dyn Runner, dir: &Path, args: &[&str]) {
    let fixed = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "init.defaultBranch=main",
    ];
    let spec = Spec {
        dir: Some(dir.to_path_buf()),
        args: fixed.iter().chain(args).map(OsString::from).collect(),
        ..Spec::default()
    };
    let output = runner
        .run(&Call::new(ctx.clone()), Path::new("git"), spec)
        .await;
    assert!(output.is_ok_and(|out| out.code == 0), "git {args:?}");
}

struct Protecting;

impl GitSettings for Protecting {
    fn app(&self) -> AppGit {
        AppGit {
            protected_branches: vec!["main".to_owned()],
            auto_fetch_minutes: 0,
        }
    }

    fn repo(&self, _root: &Path) -> RepoGit {
        RepoGit::default()
    }
}

#[derive(Default)]
pub(crate) struct Counting {
    pub(crate) attached: AtomicUsize,
    pub(crate) stopped: Arc<AtomicUsize>,
    pub(crate) closed: AtomicUsize,
    /// What happened, in order.
    pub(crate) order: Order,
}

pub(crate) type Order = Arc<Mutex<Vec<&'static str>>>;

struct One(Arc<AtomicUsize>, Order);

impl Attached for One {
    fn refs_changed(&self) {
        self.1.lock().unwrap().push("extension hears");
    }

    fn stop(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.1.lock().unwrap().push("extension stops");
            self.0.fetch_add(1, Ordering::SeqCst);
        })
    }
}

impl EntryExtension for Counting {
    fn attach(&self, _entry: &Arc<RepoEntry>) -> Box<dyn Attached> {
        self.attached.fetch_add(1, Ordering::SeqCst);
        Box::new(One(self.stopped.clone(), self.order.clone()))
    }

    fn closed(&self) {
        self.closed.fetch_add(1, Ordering::SeqCst);
    }
}

pub(crate) struct Fixture {
    pub(crate) call: Call,
    runner: Arc<dyn Runner>,
    pub(crate) log: Log,
    pub(crate) registry: Arc<Registry>,
    pub(crate) counting: Arc<Counting>,
    folder: tempfile::TempDir,
}

impl Fixture {
    pub(crate) async fn new(ctx: Ctx, linger: Duration) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let runner: Arc<dyn Runner> = Arc::new(UserRunner::new());
        git_in(&ctx, runner.as_ref(), folder.path(), &["init", "-q"]).await;
        for config in [
            ["config", "user.name", "t"],
            ["config", "user.email", "t@example.invalid"],
            ["config", "commit.gpgsign", "false"],
            ["config", "tag.gpgsign", "false"],
        ] {
            git_in(&ctx, runner.as_ref(), folder.path(), &config).await;
        }
        let commit = ["commit", "-q", "--allow-empty", "-m", "one"];
        git_in(&ctx, runner.as_ref(), folder.path(), &commit).await;
        let counting = Arc::new(Counting::default());
        let log = Log::new(Arc::new(SystemClock));
        let registry = Registry::new(Deps {
            ctx: ctx.clone(),
            runner: runner.clone(),
            log: Some(log.clone()),
            broker: None,
            settings: Arc::new(Protecting),
            extensions: vec![counting.clone()],
            linger,
        });
        Self {
            call: Call::new(ctx),
            runner,
            log,
            registry,
            counting,
            folder,
        }
    }

    pub(crate) async fn hold(&self) -> Hold {
        let held = self
            .registry
            .acquire(&self.call, Path::new("git"), self.folder.path(), false)
            .await;
        held.unwrap()
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    pub(crate) fn write(&self, name: &str, text: &str) {
        std::fs::write(self.path(name), text).unwrap();
    }

    pub(crate) fn commit_file(&self, name: &str, text: &str) -> impl Future<Output = ()> {
        self.write(name, text);
        async move {
            self.git(&["add", "-A"]).await;
            self.git(&["commit", "-q", "-m", "change"]).await;
        }
    }

    pub(crate) async fn git(&self, args: &[&str]) {
        git_in(
            &self.call.ctx,
            self.runner.as_ref(),
            self.folder.path(),
            args,
        )
        .await;
    }
}

pub(crate) fn run(linger: Duration, test: impl AsyncFnOnce(Fixture) + Send + 'static) {
    let (_backend, ctx) = testkit::start(Vec::new()).unwrap();
    let inner = ctx.clone();
    // The future borrows across awaits, so it is built on the thread that drives it.
    let done = ctx.blocking(move || {
        let runtime = tokio::runtime::Handle::current();
        runtime.block_on(async move { test(Fixture::new(inner, linger).await).await });
    });
    testkit::wait(&ctx, done).unwrap().unwrap();
}

pub(crate) async fn eventually(what: &str, done: impl Fn() -> bool) {
    let wait = async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    assert!(tokio::time::timeout(SOON, wait).await.is_ok(), "{what}");
}
