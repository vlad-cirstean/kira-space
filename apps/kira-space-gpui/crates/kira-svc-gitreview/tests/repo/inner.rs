use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use kira_service::{BoxFuture, Ctx, testkit};
use kira_svc_gitclient::{Call, Input, Output, Process, RunError, Runner, Spec, UserRunner};
use kira_svc_gitreview::{FileRecord, GitReviews, RepoReview, WorkingReview};
use kira_svc_gitsession::{AppGit, Deps, GitSettings, Hold, Registry, RepoEntry, RepoGit};
use kira_wire::gitreview::LineRange;

struct Plain;

impl GitSettings for Plain {
    fn app(&self) -> AppGit {
        AppGit {
            protected_branches: Vec::new(),
            auto_fetch_minutes: 0,
        }
    }

    fn repo(&self, _root: &Path) -> RepoGit {
        RepoGit::default()
    }
}

/// Runs git and counts the `merge-base` calls.
struct Counting(UserRunner, Arc<AtomicUsize>);

impl Counting {
    fn see(&self, spec: &Spec) {
        if spec.args.iter().any(|arg| arg == "merge-base") {
            self.1.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl Runner for Counting {
    fn run<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>> {
        self.see(&spec);
        self.0.run(call, git, spec)
    }

    fn start<'a>(
        &'a self,
        call: &'a Call,
        git: &'a Path,
        spec: Spec,
        input: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>> {
        self.see(&spec);
        self.0.start(call, git, spec, input)
    }
}

pub(crate) struct Repo {
    pub(crate) call: Call,
    runner: Arc<dyn Runner>,
    pub(crate) merge_bases: Arc<AtomicUsize>,
    pub(crate) reviews: Arc<GitReviews>,
    registry: Arc<Registry>,
    hold: Option<Hold>,
    folder: tempfile::TempDir,
    data: tempfile::TempDir,
}

impl Repo {
    /// A repository on `main` with no commit.
    pub(crate) async fn new(ctx: Ctx) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let merge_bases = Arc::new(AtomicUsize::new(0));
        let runner: Arc<dyn Runner> = Arc::new(Counting(UserRunner::new(), merge_bases.clone()));
        let reviews = GitReviews::new(&ctx, data.path().join("review.db"));
        let registry = Registry::new(Deps {
            ctx: ctx.clone(),
            runner: runner.clone(),
            log: None,
            broker: None,
            settings: Arc::new(Plain),
            extensions: vec![reviews.clone()],
            linger: Duration::ZERO,
        });
        let repo = Self {
            call: Call::new(ctx),
            runner,
            merge_bases,
            reviews,
            registry,
            hold: None,
            folder,
            data,
        };
        repo.git(&["init", "-q"]).await;
        repo
    }

    pub(crate) fn dir(&self) -> PathBuf {
        self.folder.path().to_path_buf()
    }

    pub(crate) fn db(&self) -> PathBuf {
        self.data.path().join("review.db")
    }

    pub(crate) fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        std::fs::write(self.folder.path().join(name), content).unwrap();
    }

    /// The output of git, trimmed; panics unless it exits 0.
    pub(crate) async fn git(&self, args: &[&str]) -> String {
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
            dir: Some(self.dir()),
            args: fixed.iter().chain(args).map(OsString::from).collect(),
            ..Spec::default()
        };
        let output = self
            .runner
            .run(&self.call, Path::new("git"), spec)
            .await
            .unwrap();
        assert_eq!(output.code, 0, "git {args:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    /// Everything in the folder as one commit, and its id.
    pub(crate) async fn commit(&self) -> String {
        self.git(&["add", "-A"]).await;
        self.git(&["commit", "-q", "-m", "change"]).await;
        self.head().await
    }

    /// The last commit rewritten with what is in the folder.
    pub(crate) async fn amend(&self) -> String {
        self.git(&["add", "-A"]).await;
        self.git(&["commit", "-q", "--amend", "-m", "amended"])
            .await;
        self.head().await
    }

    /// Drops every commit no ref reaches.
    pub(crate) async fn prune(&self) {
        self.git(&["reflog", "expire", "--expire=now", "--all"])
            .await;
        self.git(&["gc", "-q", "--prune=now"]).await;
    }

    pub(crate) async fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).await
    }

    pub(crate) async fn blob(&self, rev: &str, path: &str) -> String {
        self.git(&["rev-parse", &format!("{rev}:{path}")]).await
    }

    pub(crate) async fn entry(&mut self) -> Arc<RepoEntry> {
        if self.hold.is_none() {
            let hold = self
                .registry
                .acquire(&self.call, Path::new("git"), self.folder.path(), true)
                .await
                .unwrap();
            self.hold = Some(hold);
        }
        let entry: &Arc<RepoEntry> = self.hold.as_ref().unwrap();
        entry.clone()
    }

    /// The review, once the entry knows the current tip of the checked-out branch.
    pub(crate) async fn review(&mut self) -> RepoReview {
        let entry = self.entry().await;
        let branch = self.git(&["symbolic-ref", "--short", "HEAD"]).await;
        let head = self.head().await;
        let seen = async {
            loop {
                if entry.branch_tip(&self.call, &branch).await.ok().as_deref() == Some(&head) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let waited = tokio::time::timeout(Duration::from_secs(10), seen).await;
        assert!(waited.is_ok(), "the watcher told of {head}");
        self.reviews.of(&entry).unwrap()
    }

    /// The uncommitted review of the repository's own worktree.
    /// Marks the whole of `path` on `main`.
    pub(crate) async fn mark(&mut self, path: &str) -> FileRecord {
        let review = self.review().await;
        let marked = review.mark(&self.call, "main", path, true, None).await;
        marked.unwrap()
    }

    pub(crate) async fn working(&mut self) -> WorkingReview {
        let review = self.review().await;
        let dir = self.dir();
        review.working(&self.call, "main", &dir).await.unwrap()
    }
}

pub(crate) fn lr(start: i64, end: i64) -> LineRange {
    LineRange { start, end }
}

pub(crate) fn run(test: impl AsyncFnOnce(Ctx) + Send + 'static) {
    let (_backend, ctx) = testkit::start(Vec::new()).unwrap();
    let inner = ctx.clone();
    // The future borrows across awaits, so it is built on the thread that drives it.
    let done = ctx.blocking(move || {
        tokio::runtime::Handle::current().block_on(test(inner));
    });
    testkit::wait(&ctx, done).unwrap().unwrap();
}
