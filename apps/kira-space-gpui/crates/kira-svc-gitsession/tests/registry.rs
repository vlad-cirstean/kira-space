#[cfg(test)]
mod registry {
    use std::ffi::OsString;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use kira_service::{BoxFuture, Ctx, testkit};
    use kira_svc_gitclient::{Call, Runner, Spec, UserRunner};
    use kira_svc_gitsession::{Attached, ChangeKind, Deps, EntryExtension, Registry, RepoEntry};
    use tokio::sync::mpsc;

    const SOON: Duration = Duration::from_secs(10);

    async fn git(ctx: &Ctx, runner: &dyn Runner, dir: &Path, args: &[&str]) {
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

    #[derive(Default)]
    struct Counting {
        attached: AtomicUsize,
        stopped: Arc<AtomicUsize>,
        closed: AtomicUsize,
    }

    struct One(Arc<AtomicUsize>);

    impl Attached for One {
        fn stop(&self) -> BoxFuture<'_, ()> {
            Box::pin(async move {
                self.0.fetch_add(1, Ordering::SeqCst);
            })
        }
    }

    impl EntryExtension for Counting {
        fn attach(&self, _entry: &Arc<RepoEntry>) -> Box<dyn Attached> {
            self.attached.fetch_add(1, Ordering::SeqCst);
            Box::new(One(self.stopped.clone()))
        }

        fn closed(&self) {
            self.closed.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct Fixture {
        call: Call,
        runner: Arc<dyn Runner>,
        registry: Arc<Registry>,
        counting: Arc<Counting>,
        folder: tempfile::TempDir,
    }

    impl Fixture {
        async fn new(ctx: Ctx, linger: Duration) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let runner: Arc<dyn Runner> = Arc::new(UserRunner::new());
            git(&ctx, runner.as_ref(), folder.path(), &["init", "-q"]).await;
            let commit = ["commit", "-q", "--allow-empty", "-m", "one"];
            git(&ctx, runner.as_ref(), folder.path(), &commit).await;
            let counting = Arc::new(Counting::default());
            let registry = Registry::new(Deps {
                ctx: ctx.clone(),
                runner: runner.clone(),
                extensions: vec![counting.clone()],
                linger,
            });
            Self {
                call: Call::new(ctx),
                runner,
                registry,
                counting,
                folder,
            }
        }

        async fn hold(&self) -> kira_svc_gitsession::Hold {
            let held = self
                .registry
                .acquire(&self.call, Path::new("git"), self.folder.path())
                .await;
            held.unwrap()
        }

        async fn git(&self, args: &[&str]) {
            git(
                &self.call.ctx,
                self.runner.as_ref(),
                self.folder.path(),
                args,
            )
            .await;
        }
    }

    fn run(linger: Duration, test: impl AsyncFnOnce(Fixture) + Send + 'static) {
        let (_backend, ctx) = testkit::start(Vec::new()).unwrap();
        let inner = ctx.clone();
        // The future borrows across awaits, so it is built on the thread that drives it.
        let done = ctx.blocking(move || {
            let runtime = tokio::runtime::Handle::current();
            runtime.block_on(async move { test(Fixture::new(inner, linger).await).await });
        });
        testkit::wait(&ctx, done).unwrap().unwrap();
    }

    async fn eventually(what: &str, done: impl Fn() -> bool) {
        let wait = async {
            while !done() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        assert!(tokio::time::timeout(SOON, wait).await.is_ok(), "{what}");
    }

    #[test]
    fn holds_share_an_entry_that_lingers_and_then_ends() {
        run(Duration::from_millis(200), async |fixture: Fixture| {
            let first = fixture.hold().await;
            let second = fixture.hold().await;
            assert!(Arc::ptr_eq(&first, &second));
            assert_eq!(fixture.registry.held(), 1);
            assert_eq!(fixture.counting.attached.load(Ordering::SeqCst), 1);
            let repo_id = first.repo.identity.summary.repo_id.clone();
            let entry = Arc::clone(&first);
            drop(first);
            assert!(fixture.registry.is_open(&repo_id));
            drop(second);
            assert!(!fixture.registry.is_open(&repo_id));

            // A hold taken while it lingers reuses it, and the old timer does nothing.
            let again = fixture.hold().await;
            assert!(Arc::ptr_eq(&entry, &again));
            tokio::time::sleep(Duration::from_millis(400)).await;
            assert!(!entry.is_torn_down());
            drop(again);

            eventually("the entry ends", || entry.is_torn_down()).await;
            let stopped = fixture.counting.stopped.clone();
            eventually("the extension stops", || {
                stopped.load(Ordering::SeqCst) == 1
            })
            .await;
            assert!(entry.cat_file().is_err());
            let after = fixture.hold().await;
            assert!(!Arc::ptr_eq(&entry, &after));
        });
    }

    #[test]
    fn subscribers_hear_of_changes_and_the_head_follows() {
        run(Duration::from_secs(60), async |fixture: Fixture| {
            let hold = fixture.hold().await;
            let (to, mut from) = mpsc::unbounded_channel();
            let subscription = hold.subscribe(move |kind| {
                to.send(kind).ok();
            });
            let generation = hold.generation();
            fixture.git(&["switch", "-q", "-c", "topic"]).await;
            let heard = tokio::time::timeout(SOON, async {
                while from
                    .recv()
                    .await
                    .is_some_and(|kind| kind != ChangeKind::Refs)
                {}
            });
            assert!(heard.await.is_ok(), "no refs change");
            assert!(hold.generation() > generation);
            assert_eq!(hold.head(&fixture.call).await.unwrap().name, "topic");

            hold.signal_change_requests();
            let heard = tokio::time::timeout(SOON, async {
                while from
                    .recv()
                    .await
                    .is_some_and(|kind| kind != ChangeKind::ChangeRequests)
                {}
            });
            assert!(heard.await.is_ok(), "no change request signal");
            drop(subscription);
        });
    }

    #[test]
    fn close_ends_every_entry_and_refuses_later_holds() {
        run(Duration::from_secs(60), async |fixture: Fixture| {
            let hold = fixture.hold().await;
            let cat_file = hold.cat_file().unwrap();
            assert!(cat_file.check(&fixture.call.ctx, "HEAD").await.is_ok());
            fixture.registry.close().await;
            assert!(hold.is_torn_down());
            assert_eq!(fixture.counting.stopped.load(Ordering::SeqCst), 1);
            assert_eq!(fixture.counting.closed.load(Ordering::SeqCst), 1);
            assert_eq!(fixture.registry.held(), 0);
            let refused = fixture
                .registry
                .acquire(&fixture.call, Path::new("git"), fixture.folder.path())
                .await;
            assert_eq!(refused.err().map(|error| error.code()), Some("E_CONFLICT"));
        });
    }
}
