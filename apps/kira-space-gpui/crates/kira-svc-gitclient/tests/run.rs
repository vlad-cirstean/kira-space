// `allow-expect-in-tests` does not reach a test's helpers.
#![allow(clippy::expect_used)]

mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kira_svc_gitclient::{Call, ErrorKind, Input, Output, RunError, Runner, Spec};
use support::{Sandbox, args, world};
use tokio::time::timeout;

/// Well over the 2 s between SIGTERM and SIGKILL.
const STOPPED: Duration = Duration::from_secs(4);

fn spec(list: &[&str]) -> Spec {
    Spec {
        args: args(list),
        ..Spec::default()
    }
}

async fn run(call: &Call, runner: &dyn Runner, git: &Path) -> Result<Output, RunError> {
    runner.run(call, git, spec(&["--version"])).await
}

#[tokio::test(flavor = "multi_thread")]
async fn run_answers_exit_codes_cancel_and_a_missing_program() {
    let (world, sandbox) = (world(), Sandbox::new());
    let (call, runner, git) = (world.call(), sandbox.runner(), PathBuf::from("git"));

    let output = run(&call, &*runner, &git).await.expect("version");
    assert_eq!(output.code, 0);
    assert!(output.stdout.starts_with(b"git "));

    let failed = runner
        .run(&call, &git, spec(&["not-a-real-subcommand"]))
        .await
        .expect("an exit code is no error");
    assert_ne!(failed.code, 0);

    let (cancelled, cancel) = world.cancellable();
    cancel.cancel();
    let error = run(&cancelled, &*runner, &git)
        .await
        .expect_err("cancelled");
    assert_eq!(error.kind, ErrorKind::Cancelled);

    assert!(
        run(&call, &*runner, Path::new("/no/such/git-binary"))
            .await
            .is_err()
    );

    let gone = Spec {
        dir: Some(sandbox.path("gone")),
        ..spec(&["status"])
    };
    let error = runner.run(&call, &git, gone).await.expect_err("no folder");
    assert_eq!(error.kind, ErrorKind::NotARepository);
}

#[tokio::test(flavor = "multi_thread")]
async fn stdout_streams_before_wait_and_close_after_wait_does_nothing() {
    let (world, sandbox) = (world(), Sandbox::new());
    let (call, runner, git) = (world.call(), sandbox.runner(), PathBuf::from("git"));
    let mut process = runner
        .start(&call, &git, spec(&["--version"]), Input::Closed)
        .await
        .expect("start");
    let mut first = [0; 4];
    let mut got = 0;
    while got < first.len() {
        got += process.read(&mut first[got..]).await.expect("read");
    }
    assert_eq!(&first, b"git ");
    let mut rest = [0; 256];
    while process.read(&mut rest).await.expect("read") > 0 {}
    assert_eq!(process.wait().await.expect("wait").code, 0);
    process.close().await;
    process.close().await;
    assert_eq!(process.wait().await.expect("same answer").code, 0);
}

/// All of stdout, within the stop window.
async fn drain(process: &mut kira_svc_gitclient::Process) -> Vec<u8> {
    let mut all = Vec::new();
    let mut chunk = [0; 256];
    timeout(STOPPED, async {
        loop {
            match process.read(&mut chunk).await.expect("read") {
                0 => break,
                read => all.extend_from_slice(&chunk[..read]),
            }
        }
    })
    .await
    .expect("stdout never ended");
    all
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_kills_and_unblocks_the_reader() {
    let (world, sandbox) = (world(), Sandbox::new());
    let shim = sandbox.shim("sleep 30\necho done");
    let runner = sandbox.runner();
    let (call, cancel) = world.cancellable();
    let mut process = runner
        .start(&call, &shim, spec(&["--version"]), Input::Closed)
        .await
        .expect("start");
    let started = Instant::now();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.cancel();
    });
    drain(&mut process).await;
    assert!(started.elapsed() < STOPPED);
    assert_ne!(process.wait().await.expect("wait").code, 0);
}

const GRANDCHILD: &str = "echo hello\n( sleep 30 & )\nexit 0";

#[tokio::test(flavor = "multi_thread")]
async fn a_grandchild_does_not_hold_the_pipe_open() {
    let (world, sandbox) = (world(), Sandbox::new());
    let shim = sandbox.shim(GRANDCHILD);
    let runner = sandbox.runner();
    let (call, cancel) = world.cancellable();

    let output = timeout(
        Duration::from_secs(3),
        runner.run(&world.call(), &shim, spec(&[])),
    )
    .await
    .expect("a buffered run hung")
    .expect("run");
    assert_eq!(output.stdout, b"hello\n");

    let mut process = runner
        .start(&call, &shim, spec(&[]), Input::Closed)
        .await
        .expect("start");
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel.cancel();
    });
    assert_eq!(drain(&mut process).await, b"hello\n");
}

// An agent that can write a worktree's git config sets core.fsmonitor to a command; Kira's own git
// runs outside its sandbox and must not run it.
#[tokio::test(flavor = "multi_thread")]
async fn a_repository_fsmonitor_command_is_not_run() {
    let (world, sandbox) = (world(), Sandbox::new());
    let repo = sandbox.init("repo");
    let marker = sandbox.path("ran");
    let hook = sandbox.shim(&format!("touch '{}'", marker.display()));
    sandbox.git(
        &repo,
        &["config", "core.fsmonitor", &hook.to_string_lossy()],
    );
    let status = Spec {
        dir: Some(repo),
        ..spec(&["status"])
    };
    let output = sandbox
        .runner()
        .run(&world.call(), Path::new("git"), status)
        .await
        .expect("status");
    assert_eq!(output.code, 0);
    assert!(!marker.exists(), "the repository's fsmonitor command ran");
}
