use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures_util::future::{BoxFuture, join_all};
use kira_base::sync::lock;
use kira_process::Pid;
use tokio::runtime::Handle;
use tokio::task::JoinHandle;

use super::*;

#[derive(Default)]
struct Calls {
    acquired: bool,
    acquires: u32,
    releases: u32,
    lost: Option<Lost>,
}

struct Fake(Arc<Mutex<Calls>>);

impl Driver for Fake {
    fn acquire(&mut self, lost: Lost) -> BoxFuture<'_, io::Result<()>> {
        let mut calls = lock(&self.0);
        assert!(!calls.acquired, "taken twice");
        calls.acquired = true;
        calls.acquires += 1;
        calls.lost = Some(lost);
        Box::pin(async { Ok(()) })
    }

    fn release(&mut self) {
        let mut calls = lock(&self.0);
        assert!(calls.acquired, "given back without a hold");
        calls.acquired = false;
        calls.releases += 1;
    }

    fn supported(&self) -> bool {
        true
    }
}

fn controller() -> (Controller, Arc<Mutex<Calls>>) {
    let calls = Arc::new(Mutex::new(Calls::default()));
    (Controller::new(Box::new(Fake(calls.clone()))), calls)
}

fn counts(calls: &Mutex<Calls>) -> (u32, u32) {
    let calls = lock(calls);
    (calls.acquires, calls.releases)
}

fn lose(calls: &Mutex<Calls>, why: &str) {
    let lost = {
        let mut calls = lock(calls);
        calls.acquired = false;
        calls.lost.take()
    };
    lost.expect("a hold to lose")(why.to_owned());
}

#[tokio::test]
async fn one_reason_takes_one_hold_however_often_it_is_set() {
    let (controller, calls) = controller();
    for _ in 0..3 {
        controller.set(Reason::Manual, true).await;
    }
    assert_eq!(counts(&calls), (1, 0));
    assert!(controller.held());
    assert!(controller.status().manual);
}

#[tokio::test]
async fn the_hold_stays_while_any_reason_is_set_and_ends_once() {
    let (controller, calls) = controller();
    controller.set(Reason::Manual, true).await;
    controller.set(Reason::Agent, true).await;
    controller.set(Reason::Manual, false).await;
    assert_eq!(counts(&calls), (1, 0), "released early");
    assert!(controller.held());
    controller.set(Reason::Agent, false).await;
    controller.set(Reason::Agent, false).await;
    assert_eq!(counts(&calls), (1, 1));
    assert!(!controller.held());
    controller.set(Reason::Agent, true).await;
    assert_eq!(counts(&calls), (2, 1));
}

#[tokio::test]
async fn rearm_renews_a_hold_and_does_nothing_while_idle() {
    let (controller, calls) = controller();
    controller.rearm().await;
    assert_eq!(counts(&calls), (0, 0));
    controller.set(Reason::Manual, true).await;
    controller.rearm().await;
    assert_eq!(counts(&calls), (2, 1));
    assert!(controller.held());
    controller.close().await;
    controller.close().await;
    assert_eq!(counts(&calls), (2, 2));
}

#[tokio::test]
async fn a_hold_that_ended_by_itself_is_reported_and_taken_again() {
    let (controller, calls) = controller();
    controller.set(Reason::Manual, true).await;
    lose(&calls, "gone");
    assert!(!controller.held());
    assert_eq!(controller.status().error, "gone");
    controller.set(Reason::Manual, true).await;
    assert_eq!(counts(&calls).0, 2);
    assert!(controller.held());
    assert_eq!(controller.status().error, "");
}

#[tokio::test]
async fn the_end_of_an_old_hold_changes_nothing() {
    let (controller, calls) = controller();
    controller.set(Reason::Manual, true).await;
    let old = lock(&calls).lost.take().expect("first hold");
    controller.rearm().await;
    old("the first child".to_owned());
    assert!(controller.held());
    assert_eq!(controller.status().error, "");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn racing_reasons_never_take_twice_or_release_early() {
    let (controller, calls) = controller();
    let toggle = |reason| {
        let controller = &controller;
        async move {
            for _ in 0..200 {
                controller.set(reason, true).await;
                controller.set(reason, false).await;
            }
        }
    };
    join_all([toggle(Reason::Manual), toggle(Reason::Agent)]).await;
    assert!(!controller.held());
    let (acquires, releases) = counts(&calls);
    assert_eq!(acquires, releases);
}

/// Spawns on the test's runtime and keeps the handles.
fn spawner() -> (Spawn, Arc<Mutex<Vec<JoinHandle<()>>>>) {
    let handles = Arc::new(Mutex::new(Vec::new()));
    let kept = handles.clone();
    let runtime = Handle::current();
    let spawn: Spawn = Arc::new(move |work| lock(&kept).push(runtime.spawn(work)));
    (spawn, handles)
}

/// A stand-in for `caffeinate` that writes its pid and then runs `body`.
fn script(dir: &tempfile::TempDir, body: &str) -> (PathBuf, PathBuf) {
    let program = dir.path().join("fake-caffeinate.sh");
    let pids = dir.path().join("pids");
    let text = format!("#!/bin/sh\necho $$ >> '{}'\n{body}\n", pids.display());
    std::fs::write(&program, text).expect("script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("mode");
    (program, pids)
}

fn alive(pid: &str) -> bool {
    let pid = pid.parse().ok().and_then(Pid::from_raw).expect("a pid");
    rustix::process::test_kill_process(pid).is_ok()
}

async fn pids(file: &std::path::Path, count: usize) -> Vec<String> {
    loop {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let found: Vec<String> = text.lines().map(str::to_owned).collect();
        if found.len() >= count && text.ends_with('\n') {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn release_ends_the_child_and_an_old_child_reports_nothing() {
    let dir = tempfile::tempdir().expect("dir");
    let (program, file) = script(&dir, "exec sleep 300");
    let (spawn, handles) = spawner();
    let mut driver = Caffeinate::with_program(spawn, program);
    let lost: Arc<Mutex<Vec<String>>> = Arc::default();
    let report = || -> Lost {
        let lost = lost.clone();
        Box::new(move |why| lock(&lost).push(why))
    };

    driver.acquire(report()).await.expect("first start");
    let first = pids(&file, 1).await.remove(0);
    assert!(alive(&first));
    driver.release();
    driver.acquire(report()).await.expect("second start");
    let handle = lock(&handles).remove(0);
    handle.await.expect("first watch");
    let second = pids(&file, 2).await.remove(1);
    assert!(!alive(&first), "the first child lives on");
    assert!(alive(&second));

    driver.release();
    let handle = lock(&handles).remove(0);
    handle.await.expect("second watch");
    assert!(!alive(&second));
    assert!(lock(&lost).is_empty(), "a release was reported as a loss");
}

#[tokio::test]
async fn an_abandoned_take_ends_its_child() {
    let dir = tempfile::tempdir().expect("dir");
    let (program, _) = script(&dir, "exec sleep 300");
    let (spawn, handles) = spawner();
    let mut driver = Caffeinate::with_program(spawn, program);

    drop(driver.acquire(Box::new(|_| {})));
    let handle = lock(&handles).remove(0);
    let ended = tokio::time::timeout(std::time::Duration::from_secs(5), handle).await;
    ended.expect("the child lives on").expect("watch");
}

#[tokio::test]
async fn a_child_that_exits_by_itself_is_a_loss() {
    let dir = tempfile::tempdir().expect("dir");
    let (program, _) = script(&dir, "exit 3");
    let (spawn, handles) = spawner();
    let controller = Controller::new(Box::new(Caffeinate::with_program(spawn, program)));
    controller.set(Reason::Manual, true).await;
    let handle = lock(&handles).remove(0);
    handle.await.expect("watch");
    assert!(!controller.held());
    assert_eq!(
        controller.status().error,
        "keepawake: caffeinate exited with status 3"
    );
}

#[tokio::test]
async fn a_program_that_cannot_start_leaves_nothing_held() {
    let (spawn, _) = spawner();
    let missing = PathBuf::from("/nonexistent/caffeinate");
    let controller = Controller::new(Box::new(Caffeinate::with_program(spawn, missing)));
    controller.set(Reason::Manual, true).await;
    assert!(!controller.held());
    assert!(
        controller
            .status()
            .error
            .starts_with("keepawake: start caffeinate: ")
    );
}

/// The real program: it ends with the process it watches, and the driver starts it.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn the_real_caffeinate_ends_with_the_watched_process() {
    use std::ffi::OsString;
    use std::time::Duration;

    use kira_process::{Group, Kill, Options, Sink, Stdin, own_env, run};
    use tokio::sync::oneshot;
    use tokio_util::sync::CancellationToken;

    let options = |on_start| Options {
        dir: None,
        env: own_env(),
        group: Group::Group,
        stdin: Stdin::Null,
        stdout: Sink::Null,
        stderr: Sink::Null,
        timeout: Some(Duration::from_secs(60)),
        grace: Duration::from_secs(1),
        kill: Kill::Now,
        on_start,
    };
    let argv = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
    let end = CancellationToken::new();
    let (started, pid) = oneshot::channel();
    let sleep = argv(&["sleep", "300"]);
    let watched = run(
        &end,
        &sleep,
        options(Some(Box::new(move |pid: Pid| {
            started.send(pid).ok();
            Box::new(())
        }))),
    );
    let held = async {
        let pid = pid.await.expect("watched pid").as_raw_nonzero().to_string();
        let words = argv(&["/usr/bin/caffeinate", "-i", "-s", "-w", &pid]);
        let never = CancellationToken::new();
        let caffeinate = run(&never, &words, options(None));
        let kill = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            end.cancel();
        };
        futures_util::future::join(caffeinate, kill).await.0
    };
    let (_, exit) = futures_util::future::join(watched, held).await;
    let exit = exit.expect("caffeinate ran");
    assert!(!exit.timed_out, "caffeinate outlived the watched process");
    assert_eq!(exit.code, 0);

    let (spawn, handles) = spawner();
    let controller = Controller::new(Box::new(Caffeinate::new(spawn)));
    controller.set(Reason::Manual, true).await;
    assert!(controller.held(), "{}", controller.status().error);
    controller.close().await;
    let handle = lock(&handles).remove(0);
    handle.await.expect("watch");
}
