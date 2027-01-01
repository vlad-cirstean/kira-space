// `allow-expect-in-tests` does not reach a test's helpers.
#![allow(clippy::expect_used)]

mod support;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use kira_svc_gitclient::Runner;
use kira_svc_gitclient::catfile::{CatError, Session};
use support::{Fake, Sandbox, Spy, Stdout, World, world};
use tokio::time::{sleep, timeout};

const LONG: Duration = Duration::from_secs(20);

fn session(world: &World, runner: Arc<dyn Runner>, dir: &Path, max: u64) -> Session {
    Session::new(&world.ctx, runner, "git".into(), dir.to_path_buf(), max)
}

struct Fixture {
    world: World,
    sandbox: Sandbox,
    repo: PathBuf,
    runner: Arc<Spy>,
}

/// A repository with `hello.txt`, a file with a space and one with a newline in its name.
fn fixture() -> Fixture {
    let (world, sandbox) = (world(), Sandbox::new());
    let repo = sandbox.init("repo");
    std::fs::write(repo.join("my file.txt"), "spaced\n").expect("write");
    std::fs::write(repo.join("weird\nname.txt"), "newline path content\n").expect("write");
    sandbox.commit(&repo, "hello.txt", b"hello world\n", "add files");
    let runner = sandbox.runner();
    Fixture {
        world,
        sandbox,
        repo,
        runner,
    }
}

impl Fixture {
    fn session(&self, max: u64) -> Session {
        session(&self.world, self.runner.clone(), &self.repo, max)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_blobs_and_reports_the_missing_in_step() {
    let it = fixture();
    let cat = it.session(0);
    let ctx = &it.world.ctx;

    let (info, content) = cat.read(ctx, "HEAD:hello.txt").await.expect("read");
    assert_eq!((&*info.kind, info.size), ("blob", content.len() as u64));
    assert_eq!(content, b"hello world\n");
    let (_, spaced) = cat.read(ctx, "HEAD:my file.txt").await.expect("spaced");
    assert_eq!(spaced, b"spaced\n");

    for rev in [
        "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
        "HEAD:a file that does not exist.txt",
    ] {
        let missing = cat.check(ctx, rev).await;
        assert!(matches!(missing, Err(CatError::Missing)), "{missing:?}");
    }

    let revs = ["HEAD:hello.txt", "HEAD:does-not-exist", "HEAD:my file.txt"];
    let found = cat.check_many(ctx, &revs).await.expect("check many");
    let hello = found[0].as_ref().expect("hello");
    let other = found[2].as_ref().expect("spaced");
    assert!(found[1].is_none());
    assert_ne!(hello.oid, other.oid);
    assert_eq!(
        &cat.check(ctx, "HEAD:hello.txt").await.expect("check"),
        hello
    );
    assert!(
        cat.check_many::<&str>(ctx, &[])
            .await
            .expect("none")
            .is_empty()
    );
    assert_eq!(it.runner.count("--batch-check"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newline_revision_is_refused_and_goes_one_shot() {
    let it = fixture();
    let cat = it.session(0);
    let ctx = &it.world.ctx;

    let refused = cat.check(ctx, "HEAD\nHEAD").await;
    assert!(matches!(refused, Err(CatError::InvalidRev)));
    let refused = cat.check_many(ctx, &["HEAD", "HEAD\nHEAD"]).await;
    assert!(matches!(refused, Err(CatError::InvalidRev)));
    let refused = cat.read(ctx, "HEAD:hello.txt\nHEAD").await;
    assert!(matches!(refused, Err(CatError::InvalidRev)));
    let missing = cat.check(ctx, "doesnotexist").await;
    assert!(matches!(missing, Err(CatError::Missing)));

    let rev = "HEAD:weird\nname.txt";
    let oid = it
        .sandbox
        .git(&it.repo, &["hash-object", "weird\nname.txt"]);
    assert_eq!(cat.check_one_shot(ctx, rev).await.expect("check").oid, oid);
    let (info, content) = cat.read_one_shot(ctx, rev).await.expect("read");
    assert_eq!(&*info.kind, "blob");
    assert_eq!(content, b"newline path content\n");

    let absent = "HEAD:does\nnot\nexist.txt";
    let checked = cat.check_one_shot(ctx, absent).await;
    assert!(matches!(checked, Err(CatError::Missing)));
    let read = cat.read_one_shot(ctx, absent).await;
    assert!(matches!(read, Err(CatError::Missing)));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_size_limit_is_answered_without_the_content() {
    let it = fixture();
    let cat = it.session(5);
    let ctx = &it.world.ctx;

    let large = cat.read(ctx, "HEAD:hello.txt").await;
    assert!(matches!(large, Err(CatError::TooLarge(_))), "{large:?}");
    assert_eq!(it.runner.count("--batch"), 0);

    match cat.read_one_shot(ctx, "HEAD:weird\nname.txt").await {
        Err(CatError::TooLarge(info)) => assert!(info.size > 5),
        other => panic!("want too large, got {other:?}"),
    }
    assert_eq!(it.runner.count("blob"), 0);
}

// A request's context is cancelled as it returns; the healthy process must survive that.
#[tokio::test(flavor = "multi_thread")]
async fn cancel_after_an_answer_keeps_the_process() {
    let it = fixture();
    let cat = it.session(0);
    for _ in 0..300 {
        let (call, cancel) = it.world.cancellable();
        cat.read(&call.ctx, "HEAD:hello.txt").await.expect("read");
        cancel.cancel();
    }
    cat.read(&it.world.ctx, "HEAD:hello.txt")
        .await
        .expect("last read");
    assert_eq!(it.runner.count("--batch"), 1);
}

// Writing every revision before reading would fill both pipes.
#[tokio::test(flavor = "multi_thread")]
async fn a_large_batch_does_not_deadlock() {
    let it = fixture();
    let cat = it.session(0);
    let revs = vec!["HEAD"; 20_000];
    let found = timeout(LONG, cat.check_many(&it.world.ctx, &revs))
        .await
        .expect("hung")
        .expect("check many");
    assert_eq!(found.len(), revs.len());
    assert!(found.iter().all(Option::is_some));
}

const HELLO: &str = "0123456789abcdef0123456789abcdef01234567 blob 5\nhello\n";

fn bytes(text: &str) -> Stdout {
    Stdout::Bytes(text.into())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dead_process_that_cannot_restart_fails_every_request() {
    let world = world();
    let header = HELLO.split_inclusive('\n').next().unwrap_or_default();
    // One header for each process, then the end of both.
    let fake = Fake::with([bytes(header), bytes(HELLO)]);
    let cat = Arc::new(session(&world, fake.clone(), Path::new("."), 0));
    cat.read(&world.ctx, "first").await.expect("first read");

    let reads: Vec<_> = (0..4)
        .map(|_| {
            let (cat, ctx) = (cat.clone(), world.ctx.clone());
            tokio::spawn(async move { cat.read(&ctx, "second").await })
        })
        .collect();
    let mut errors = Vec::new();
    for read in reads {
        let answer = timeout(LONG, read).await.expect("hung").expect("read");
        errors.push(answer.expect_err("a dead process answers nothing"));
    }
    let open = errors
        .iter()
        .any(|error| matches!(error, CatError::CircuitOpen));
    assert!(open, "{errors:?}");
    // Two at first, then two attempts before the third failure opens the circuit.
    assert_eq!(fake.starts(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_failure_ends_a_writer_stuck_on_a_full_pipe() {
    let world = world();
    let fake = Fake::script([(Stdout::Broken, true)]);
    let cat = session(&world, fake, Path::new("."), 0);
    let answer = timeout(LONG, cat.check_many(&world.ctx, &["a", "b"]))
        .await
        .expect("hung");
    assert!(matches!(answer, Err(CatError::Io(_))), "{answer:?}");
}

// `--batch-check` and `--batch` are two processes: a mutable revision can grow between them.
#[tokio::test(flavor = "multi_thread")]
async fn the_batch_size_is_checked_again() {
    let world = world();
    let oid = "a".repeat(40);
    let check = format!("{oid} blob 5\n{oid} blob 5\n");
    let batch = format!("{oid} blob 999\n{}\n{oid} blob 5\nhello\n", "x".repeat(999));
    let fake = Fake::with([bytes(&check), bytes(&batch)]);
    let cat = session(&world, fake.clone(), Path::new("."), 50);

    match cat.read(&world.ctx, "HEAD:big.txt").await {
        Err(CatError::TooLarge(info)) => assert_eq!(info.size, 999),
        other => panic!("want too large, got {other:?}"),
    }
    let (info, content) = cat.read(&world.ctx, "HEAD:small.txt").await.expect("read");
    assert_eq!((info.size, &*content), (5, &b"hello"[..]));
    // A blob over the limit is no failure, so neither process was replaced.
    assert_eq!(fake.starts(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_ends_a_stalled_reply_and_counts_no_failure() {
    let world = world();
    let fake = Fake::with((0..6).map(|_| Stdout::Stall));
    let cat = session(&world, fake.clone(), Path::new("."), 0);
    for _ in 0..6 {
        let (call, cancel) = world.cancellable();
        tokio::spawn(async move {
            sleep(Duration::from_millis(30)).await;
            cancel.cancel();
        });
        let answer = timeout(LONG, cat.check(&call.ctx, "deadbeef"))
            .await
            .expect("hung");
        assert!(matches!(answer, Err(CatError::Cancelled)), "{answer:?}");
    }
    assert_eq!(fake.starts(), 6);
}
