// `allow-expect-in-tests` does not reach a test's helpers.
#![allow(clippy::expect_used)]

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use kira_git_porcelain::log::{CommitRecord, WalkSpec};
use kira_svc_gitclient::Runner;
use kira_svc_gitclient::logsession::{Deps, LogError, Options, Page, Session};
use support::{Fake, Sandbox, Spy, Stdout, World, world};
use tokio::time::{sleep, timeout};

const LONG: Duration = Duration::from_secs(5);

fn session(
    world: &World,
    runner: Arc<dyn Runner>,
    dir: &Path,
    page_size: usize,
    idle: Option<Duration>,
) -> Session {
    let deps = Deps {
        runner,
        git: "git".into(),
        dir: dir.to_path_buf(),
        gate: Arc::default(),
    };
    let walk = WalkSpec::default();
    let options = Options {
        page_size,
        idle_reclaim: idle,
        ..Options::new(walk)
    };
    Session::new(&world.ctx, deps, options)
}

async fn page(world: &World, log: &Session, into: &mut Vec<CommitRecord>) -> Page {
    log.read_page(&world.call(), &mut |record| into.push(record))
        .await
        .expect("page")
}

struct Fixture {
    world: World,
    sandbox: Sandbox,
    repo: PathBuf,
    runner: Arc<Spy>,
}

fn fixture(commits: u8) -> Fixture {
    let (world, sandbox) = (world(), Sandbox::new());
    let repo = sandbox.init("repo");
    for index in 0..commits {
        sandbox.commit(&repo, "f.txt", &[index], &format!("commit {index}"));
    }
    let runner = sandbox.runner();
    Fixture {
        world,
        sandbox,
        repo,
        runner,
    }
}

impl Fixture {
    fn session(&self, page_size: usize, idle: Option<Duration>) -> Session {
        session(
            &self.world,
            self.runner.clone(),
            &self.repo,
            page_size,
            idle,
        )
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn pages_drop_and_repeat_nothing() {
    let it = fixture(7);
    let log = it.session(3, None);
    let (mut all, mut appended) = (Vec::new(), Vec::new());
    assert_eq!(log.remaining(&it.world.call()).await.expect("count"), 7);
    loop {
        let got = page(&it.world, &log, &mut all).await;
        appended.push(got.appended);
        if got.exhausted {
            break;
        }
    }
    assert_eq!(appended, [3, 3, 1]);
    let mut shas: Vec<_> = all.iter().map(|record| record.sha.clone()).collect();
    shas.sort();
    shas.dedup();
    assert_eq!(shas.len(), 7);
    assert_eq!(log.loaded().await, 7);
    assert_eq!(log.remaining(&it.world.call()).await.expect("count"), 0);
    assert_eq!(it.runner.count("rev-list"), 1);
}

// A page that ends at the last commit says so itself, and later calls do nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_exact_multiple_is_exhausted_at_once() {
    let it = fixture(6);
    for (size, pages) in [(6, 1), (3, 2)] {
        let log = it.session(size, None);
        let mut all = Vec::new();
        for index in 1..=pages {
            let got = page(&it.world, &log, &mut all).await;
            assert_eq!((got.appended, got.exhausted), (size, index == pages));
        }
        assert_eq!(all.len(), 6);
        let after = page(&it.world, &log, &mut all).await;
        assert_eq!((after.appended, after.exhausted, all.len()), (0, true, 6));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reclaimed_walk_resumes_where_it_was() {
    let it = fixture(4);
    let log = it.session(2, Some(Duration::from_millis(100)));
    let (mut first, mut second) = (Vec::new(), Vec::new());
    let got = page(&it.world, &log, &mut first).await;
    assert_eq!((got.appended, got.exhausted), (2, false));
    sleep(Duration::from_millis(600)).await;
    let got = page(&it.world, &log, &mut second).await;
    assert_eq!((got.appended, got.exhausted, got.stale), (2, true, false));
    assert_eq!(it.runner.count("log"), 2);
    assert!(second.iter().all(|record| !first.contains(record)));
}

#[tokio::test(flavor = "multi_thread")]
async fn moved_refs_make_a_resume_stale() {
    let it = fixture(4);
    let log = it.session(2, Some(Duration::from_millis(20)));
    let mut all = Vec::new();
    page(&it.world, &log, &mut all).await;
    sleep(Duration::from_millis(300)).await;
    it.sandbox.git(
        &it.repo,
        &["commit", "-q", "--allow-empty", "-m", "moved refs"],
    );
    let got = page(&it.world, &log, &mut all).await;
    assert!(got.stale, "{got:?}");
    assert_eq!((got.appended, all.len()), (0, 2));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_corrupt_record_fails_the_session_for_good() {
    let world = world();
    let record = b"sha\x00\x00an\x00ae\x00BADTIME\x00cn\x00ce\x00123\x00\x00subject\x00";
    let fake = Fake::with([
        Stdout::Bytes(record.to_vec()),
        Stdout::Bytes(record.to_vec()),
    ]);
    let log = session(&world, fake.clone(), Path::new("."), 10, None);
    for _ in 0..2 {
        let mut sink = |_| panic!("a corrupt record reached the sink");
        let answer = log.read_page(&world.call(), &mut sink).await;
        assert!(matches!(answer, Err(LogError::Failed(_))), "{answer:?}");
    }
    assert!(log.failed().await);
    // No `--skip` past the corrupt place.
    assert_eq!(fake.starts(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_mid_page_ends_the_process() {
    let world = world();
    let fake = Fake::with([Stdout::Stall]);
    let log = session(&world, fake.clone(), Path::new("."), 10, None);
    let (call, cancel) = world.cancellable();
    tokio::spawn(async move {
        sleep(Duration::from_millis(30)).await;
        cancel.cancel();
    });
    let answer = timeout(LONG, log.read_page(&call, &mut |_| {}))
        .await
        .expect("hung");
    assert!(matches!(answer, Err(LogError::Cancelled)), "{answer:?}");
    assert_eq!(*fake.closed.lock().expect("closed"), 1);
}
