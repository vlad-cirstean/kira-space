//! What a session's child is tied to: the start thread, its parent, and no descriptor of another.

use std::ffi::OsString;
use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

use kira_process::{Env, Group, Kill, Options, Sink, Stdin, own_env, pty, run, start, stream};
use kira_runner_proto::message::{MODE_PIPE, MODE_PTY};
use tempfile::tempdir;
use tokio::io::AsyncReadExt as _;
use tokio::runtime::{Builder, Handle};
use tokio_util::sync::CancellationToken;

use crate::bed::{Bed, sh};
use crate::harness::test;

/// A pool thread that ends would take a child started on it with it.
#[test]
fn child_outlives_the_blocking_pool_threads() {
    test(async || {
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let runtime = Builder::new_multi_thread()
                    .enable_all()
                    .thread_keep_alive(Duration::from_millis(50))
                    .build()
                    .expect("runtime");
                runtime.block_on(async {
                    let temp = tempdir().expect("temp dir");
                    let bed = Bed::new(temp.path(), |_| {});
                    let mut sessions = Vec::new();
                    for mode in [MODE_PTY, MODE_PIPE] {
                        sessions.push(bed.start(sh(mode, mode, "sleep 30")).await);
                    }
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    for session in sessions {
                        assert!(session.is_running(), "{}", session.id());
                    }
                    bed.close().await;
                });
            });
        });
    });
}

const PARENT: &str = "KIRA_TEST_PARENT";

/// The other half of [`children_die_with_their_parent`]: in a process of its own it starts one
/// child of each kind, prints their pids and waits to be killed.
#[test]
fn parent_to_be_killed() {
    if std::env::var_os(PARENT).is_none() {
        return;
    }
    let runtime = Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let _entered = runtime.enter();
    let argv = ["sleep", "600"].map(OsString::from);
    let piped = start::piped(&argv, own_env(), None).expect("piped");
    let terminal = pty::spawn(&argv, own_env(), None, 80, 24).expect("pty");
    println!(
        "\nchildren {} {}",
        piped.pid.as_raw_nonzero(),
        terminal.pid.as_raw_nonzero()
    );
    std::thread::sleep(Duration::from_secs(60));
}

#[cfg(target_os = "linux")]
fn alive(pid: &str) -> bool {
    // A killed orphan may stay a zombie until something reaps it.
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| {
        !stat
            .rsplit(')')
            .next()
            .is_some_and(|rest| rest.starts_with(" Z"))
    })
}

#[cfg(target_os = "linux")]
#[test]
fn children_die_with_their_parent() {
    test(async || {
        let mut parent = Command::new(std::env::current_exe().expect("this program"))
            .args(["--exact", "process::parent_to_be_killed", "--nocapture"])
            .env(PARENT, "1")
            .stdout(Stdio::piped())
            .spawn()
            .expect("parent");
        let output = BufReader::new(parent.stdout.take().expect("pipe"));
        let line = output
            .lines()
            .map(|line| line.expect("line"))
            .find(|line| line.starts_with("children "))
            .expect("the pids");
        let pids: Vec<_> = line.split_whitespace().skip(1).collect();
        assert!(pids.iter().all(|pid| alive(pid)));
        parent.kill().expect("kill");
        parent.wait().expect("wait");
        crate::bed::until(|| !pids.iter().any(|pid| alive(pid))).await;
    });
}

/// Lists what the child holds open.
const LIST: [&str; 3] = ["sh", "-c", "exec ls -1 /proc/self/fd"];

fn list() -> [OsString; 3] {
    LIST.map(OsString::from)
}

fn words(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

async fn held_on_pty(env: Env) -> Vec<String> {
    let mut started = {
        // `pty::spawn` needs the runtime and blocks briefly.
        let runtime = Handle::current();
        tokio::task::spawn_blocking(move || {
            let _entered = runtime.enter();
            pty::spawn(&list(), env, None, 80, 24)
        })
        .await
        .expect("task")
        .expect("pty")
    };
    let mut bytes = Vec::new();
    started
        .output
        .read_to_end(&mut bytes)
        .await
        .expect("output");
    started.child.wait().await.expect("exit");
    words(&bytes)
}

async fn held_on_run(env: Env) -> Vec<String> {
    let mut bytes = Vec::new();
    let mut keep = |more: &[u8]| bytes.extend_from_slice(more);
    let options = Options {
        dir: None,
        env,
        group: Group::Session,
        stdin: Stdin::Null,
        stdout: Sink::Each(&mut keep),
        stderr: Sink::Null,
        timeout: None,
        grace: Duration::from_secs(5),
        kill: Kill::Now,
        on_start: None,
    };
    run(&CancellationToken::new(), &list(), options)
        .await
        .expect("run");
    words(&bytes)
}

async fn held_on_stream(env: Env) -> Vec<String> {
    let spec = stream::Spec {
        argv: list().to_vec(),
        env,
        dir: None,
        group: Group::Session,
        timeout: None,
        grace: Duration::from_secs(5),
        kill: Kill::Now,
        stderr: None,
    };
    let (mut pipes, _exited, driver) = stream::start(CancellationToken::new(), spec)
        .await
        .expect("stream");
    let driver = tokio::spawn(driver);
    let mut bytes = Vec::new();
    pipes.read_to_end(&mut bytes).await.expect("output");
    drop(pipes);
    driver.await.expect("driver");
    words(&bytes)
}

#[cfg(target_os = "linux")]
#[test]
fn parallel_starts_share_no_descriptor() {
    test(async || {
        let lone = [
            held_on_pty(own_env()).await,
            held_on_run(own_env()).await,
            held_on_stream(own_env()).await,
        ];
        let many: Vec<_> = (0..300)
            .map(|i| {
                tokio::spawn(async move {
                    let held = match i % 3 {
                        0 => held_on_pty(own_env()).await,
                        1 => held_on_run(own_env()).await,
                        _ => held_on_stream(own_env()).await,
                    };
                    (i % 3, held)
                })
            })
            .collect();
        for one in many {
            let (kind, held) = crate::bed::within(one).await.expect("task");
            assert_eq!(held, lone[kind], "kind {kind}");
        }
    });
}

/// A process that keeps the output open after the child exited never pins the session: one in the
/// child's group, one that left it and stays silent, and one that left it and keeps writing.
#[cfg(target_os = "linux")]
#[test]
fn output_holder_does_not_pin_exited_child() {
    // `$0` is the file the holder names itself in, once it has left the group.
    const LEAVE: &str = r#"setsid sh -c 'echo $$ > "$0"; exec HOLD' "$0" &
        while [ ! -s "$0" ]; do sleep 0.01; done; echo done"#;
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |config| {
            config.drain_grace = Duration::from_millis(100);
        });
        let cases = [
            ("group", "sleep 30 & echo done".to_owned(), false),
            ("silent", LEAVE.replace("HOLD", "sleep 30"), true),
            (
                "writing",
                LEAVE.replace("HOLD", "yes") + "; sleep 0.05",
                false,
            ),
        ];
        for mode in [MODE_PIPE, MODE_PTY] {
            for (name, script, survives) in &cases {
                let id = format!("{mode}-{name}");
                let file = temp.path().join(&id);
                let mut spec = sh(&id, mode, script);
                spec.argv.push(file.display().to_string());
                let session = bed.start(spec).await;
                crate::bed::within(session.done().cancelled()).await;
                let code = session.info().exit.expect("exit").code;
                assert_eq!(code, 0, "{id}: the holder did not start");
                let holder = std::fs::read_to_string(&file)
                    .ok()
                    .and_then(|text| rustix::process::Pid::from_raw(text.trim().parse().ok()?));
                let lives =
                    holder.is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok());
                if *survives {
                    assert!(lives, "{id}: nothing held the output");
                }
                if let Some(holder) = holder {
                    // Gone already when nothing held it.
                    let _ = rustix::process::kill_process(holder, rustix::process::Signal::KILL);
                }
            }
        }
        bed.close().await;
    });
}
