// `allow-expect-in-tests` does not reach a test's helpers.
#![allow(clippy::expect_used)]

mod support;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use kira_service::BoxFuture;
use kira_svc_gitclient::{
    Call, ErrorKind, Gate, GateCancelled, Identity, Input, Output, Process, RunError, Runner, Spec,
    identify,
};
use support::{Sandbox, World, world};
use tokio::time::{sleep, timeout};

const LONG: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Counter {
    now: AtomicUsize,
    most: AtomicUsize,
    done: AtomicUsize,
}

impl Counter {
    async fn hold(&self) {
        let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        sleep(Duration::from_millis(2)).await;
        self.now.fetch_sub(1, Ordering::SeqCst);
        self.done.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn writes_serialise_and_each_runs_once() {
    let world = world();
    let (gate, count) = (Arc::new(Gate::default()), Arc::new(Counter::default()));
    let writes: Vec<_> = (0..20)
        .map(|_| {
            let (gate, count, ctx) = (gate.clone(), count.clone(), world.ctx.clone());
            tokio::spawn(async move {
                let _place = gate.write(&ctx).await.expect("place");
                assert!(gate.writing());
                count.hold().await;
            })
        })
        .collect();
    for write in writes {
        write.await.expect("write");
    }
    assert_eq!(count.most.load(Ordering::SeqCst), 1);
    assert_eq!(count.done.load(Ordering::SeqCst), 20);
    assert!(!gate.writing());
}

#[tokio::test(flavor = "multi_thread")]
async fn reads_overlap_up_to_four() {
    let world = world();
    let (gate, count) = (Arc::new(Gate::default()), Arc::new(Counter::default()));
    let reads: Vec<_> = (0..12)
        .map(|_| {
            let (gate, count, ctx) = (gate.clone(), count.clone(), world.ctx.clone());
            tokio::spawn(async move {
                let _place = gate.read(&ctx).await.expect("place");
                count.hold().await;
            })
        })
        .collect();
    for read in reads {
        read.await.expect("read");
    }
    let most = count.most.load(Ordering::SeqCst);
    assert!((2..=4).contains(&most), "{most} reads at once");
}

// Overlapping reads would starve a write, so a waiting write holds new reads back.
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_write_holds_new_reads_back() {
    let world = world();
    let gate = Arc::new(Gate::default());
    let first = gate.read(&world.ctx).await.expect("place");
    let write = tokio::spawn({
        let (gate, ctx) = (gate.clone(), world.ctx.clone());
        async move {
            let _place = gate.write(&ctx).await.expect("place");
            sleep(Duration::from_millis(20)).await;
        }
    });
    sleep(Duration::from_millis(50)).await;
    let read = tokio::spawn({
        let (gate, ctx) = (gate.clone(), world.ctx.clone());
        async move {
            gate.read(&ctx).await.expect("place");
            gate.writing()
        }
    });
    sleep(Duration::from_millis(150)).await;
    assert!(!read.is_finished(), "a read passed a waiting write");
    drop(first);
    timeout(LONG, write).await.expect("write").expect("write");
    let overlapped = timeout(LONG, read).await.expect("read").expect("read");
    assert!(!overlapped, "a read ran during the write");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_wait_takes_no_place_and_a_free_gate_admits() {
    let world = world();
    let gate = Gate::default();
    let (call, cancel) = world.cancellable();
    cancel.cancel();
    drop(gate.write(&call.ctx).await.expect("a free gate admits"));
    let held = gate.write(&world.ctx).await.expect("place");
    let refused = gate.write(&call.ctx).await.err();
    assert_eq!(refused, Some(GateCancelled));
    drop(held);
    timeout(LONG, gate.write(&world.ctx))
        .await
        .expect("no place leaked")
        .expect("place");
}

async fn open(world: &World, sandbox: &Sandbox, dir: &Path) -> Result<Identity, RunError> {
    identify(&world.call(), &*sandbox.runner(), Path::new("git"), dir).await
}

#[tokio::test(flavor = "multi_thread")]
async fn identify_names_branch_unborn_detached_and_a_shared_tag_name() {
    let (world, sandbox) = (world(), Sandbox::new());
    let repo = sandbox.init("repo");
    let unborn = open(&world, &sandbox, &repo).await.expect("unborn").summary;
    assert_eq!((&*unborn.head.kind, &*unborn.head.name), ("unborn", "main"));

    sandbox.commit(&repo, "README.md", b"hello\n", "initial commit");
    let summary = open(&world, &sandbox, &repo).await.expect("branch").summary;
    assert!(!summary.is_bare && !summary.is_linked_worktree);
    assert_eq!(summary.root, repo.to_string_lossy());
    assert_eq!(summary.git_dir, repo.join(".git").to_string_lossy());
    assert_eq!(summary.common_dir, summary.git_dir);
    assert_eq!(summary.repo_id, summary.root);
    assert_eq!(
        (&*summary.head.kind, &*summary.head.name),
        ("branch", "main")
    );

    // A tag of the branch's name must not turn the branch into "heads/main".
    sandbox.git(&repo, &["tag", "main"]);
    let tagged = open(&world, &sandbox, &repo).await.expect("tagged").summary;
    assert_eq!((&*tagged.head.kind, &*tagged.head.name), ("branch", "main"));

    let sha = sandbox.git(&repo, &["rev-parse", "HEAD"]);
    sandbox.git(&repo, &["checkout", "-q", "--detach", &sha]);
    let detached = open(&world, &sandbox, &repo)
        .await
        .expect("detached")
        .summary;
    assert_eq!(
        (&*detached.head.kind, &detached.head.sha),
        ("detached", &sha)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn identify_tells_bare_linked_and_no_repository() {
    let (world, sandbox) = (world(), Sandbox::new());
    let bare = sandbox.path("bare");
    std::fs::create_dir(&bare).expect("folder");
    sandbox.git(&bare, &["init", "-q", "--bare", "-b", "main"]);
    let summary = open(&world, &sandbox, &bare).await.expect("bare").summary;
    assert!(summary.is_bare && !summary.is_linked_worktree);
    assert_eq!(summary.root, "");
    assert_eq!(summary.repo_id, summary.git_dir);

    let repo = sandbox.init("repo");
    sandbox.commit(&repo, "README.md", b"hello\n", "initial commit");
    let linked = sandbox.path("linked");
    sandbox.git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            &linked.to_string_lossy(),
        ],
    );
    let main = open(&world, &sandbox, &repo).await.expect("main").summary;
    let summary = open(&world, &sandbox, &linked)
        .await
        .expect("linked")
        .summary;
    assert!(summary.is_linked_worktree);
    assert_ne!(summary.git_dir, summary.common_dir);
    assert_eq!(summary.common_dir, repo.join(".git").to_string_lossy());
    assert_eq!(summary.repo_id, summary.root);
    assert_ne!(summary.repo_id, main.repo_id);

    let plain = sandbox.path("plain");
    std::fs::create_dir(&plain).expect("folder");
    let error = open(&world, &sandbox, &plain).await.expect_err("no repo");
    assert_eq!(error.kind, ErrorKind::NotARepository);
}

/// Answers each argument line with its scripted stdout.
struct Lines(Vec<(&'static str, String)>);

impl Runner for Lines {
    fn run<'a>(
        &'a self,
        _: &'a Call,
        _: &'a Path,
        spec: Spec,
    ) -> BoxFuture<'a, Result<Output, RunError>> {
        let line: Vec<_> = spec.args.iter().map(|arg| arg.to_string_lossy()).collect();
        let line = line.join(" ");
        let (_, stdout) = self
            .0
            .iter()
            .find(|(args, _)| *args == line)
            .unwrap_or_else(|| panic!("no answer scripted for {line}"));
        let output = Output {
            stdout: stdout.clone().into_bytes(),
            ..Output::default()
        };
        Box::pin(async { Ok(output) })
    }

    fn start<'a>(
        &'a self,
        _: &'a Call,
        _: &'a Path,
        _: Spec,
        _: Input,
    ) -> BoxFuture<'a, Result<Process, RunError>> {
        panic!("identify starts nothing")
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn decomposed_rev_parse_output_is_composed_everywhere() {
    let world = world();
    let decomposed = "/Users/Jose\u{301}/dev/cafe\u{301}";
    let composed = "/Users/Jos\u{e9}/dev/caf\u{e9}";
    let runner = Lines(vec![
        ("rev-parse --is-bare-repository", "false\n".into()),
        (
            "rev-parse --path-format=absolute --absolute-git-dir",
            format!("{decomposed}/.git\n"),
        ),
        (
            "rev-parse --path-format=absolute --git-common-dir",
            format!("{decomposed}/.git\n"),
        ),
        ("rev-parse --show-toplevel", format!("{decomposed}\n")),
        ("symbolic-ref -q HEAD", "refs/heads/main\n".into()),
        ("rev-parse -q --verify HEAD", "deadbeef\n".into()),
    ]);
    let identity = identify(
        &world.call(),
        &runner,
        Path::new("git"),
        Path::new(decomposed),
    )
    .await
    .expect("identify");
    let summary = identity.summary;
    assert_eq!(summary.root, composed);
    assert_eq!(summary.git_dir, format!("{composed}/.git"));
    assert_eq!(summary.common_dir, summary.git_dir);
    assert_eq!(summary.repo_id, composed);
    assert!(!summary.is_linked_worktree);
}
