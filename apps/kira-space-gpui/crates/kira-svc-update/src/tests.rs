use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use kira_base::clock::{Clock, SystemClock};
use kira_base::sync::lock;
use kira_release::consts::{INSTALL_CONTRACT, MAX_SCRIPT_BYTES};
use kira_release::index::format_index;
use kira_release::{Asset, Release};
use kira_service::testkit::{start_with, wait};
use kira_service::{Config, Ctx, ServiceError};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;

use crate::checker::{Checker, Source};
use crate::installer::{Installer, Target};

/// Passed on the monotonic clock, beside the real one.
#[derive(Default)]
struct Time(Mutex<Duration>);

impl Time {
    fn advance(&self, by: Duration) {
        *lock(&self.0) += by;
    }
}

impl Clock for Time {
    fn now(&self) -> jiff::ZonedDateTime {
        SystemClock.now()
    }

    fn instant(&self) -> Instant {
        SystemClock.instant() + *lock(&self.0)
    }
}

fn backend(clock: Arc<dyn Clock>) -> (Arc<dyn kira_backend::Backend>, Ctx) {
    start_with(Config {
        clock,
        ..Config::default()
    })
    .expect("a backend")
}

/// Answers every request with `status` and `body`, after `delay`.
struct Server {
    url: String,
    asked: Arc<AtomicU32>,
}

fn serve(status: &'static str, body: Vec<u8>, delay: Duration) -> Server {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    listener.set_nonblocking(true).expect("a non-blocking port");
    let url = format!("http://{}/", listener.local_addr().expect("the address"));
    let asked = Arc::new(AtomicU32::new(0));
    let count = asked.clone();
    SERVERS.spawn(async move {
        let listener = TcpListener::from_std(listener).expect("the port");
        while let Ok((mut stream, _)) = listener.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            let mut request = [0u8; 4096];
            if stream.read(&mut request).await.is_err() {
                continue;
            }
            tokio::time::sleep(delay).await;
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            // A client that has enough closes early.
            stream.write_all(head.as_bytes()).await.ok();
            stream.write_all(&body).await.ok();
        }
    });
    Server { url, asked }
}

/// The test servers' own runtime: they answer whether or not a backend runs.
static SERVERS: LazyLock<Runtime> = LazyLock::new(|| Runtime::new().expect("a runtime"));

fn index() -> Vec<u8> {
    let releases = [Release {
        tag: "v1.2.0".into(),
        assets: vec![Asset {
            id: 1,
            name: "app.dmg".into(),
            state: "uploaded".into(),
            size: 10,
            digest: format!("sha256:{}", "0".repeat(64)),
        }],
        ..Release::default()
    }];
    format_index(&releases, "app.dmg", "")
        .expect("an index")
        .into_bytes()
}

fn checker(url: &str) -> Arc<Checker> {
    Checker::new(Source {
        running: "1.1.0".into(),
        agent: "test".into(),
        index_url: url.into(),
        asset: "app.dmg".into(),
    })
}

fn status(ctx: &Ctx, checker: &Arc<Checker>) -> String {
    let (checker, inner) = (checker.clone(), ctx.clone());
    wait(ctx, async move { checker.status(&inner).await.step.target }).expect("a status")
}

#[test]
fn callers_that_ask_together_share_one_fetch() {
    let server = serve("200 OK", index(), Duration::from_millis(100));
    let (_backend, ctx) = backend(Arc::new(SystemClock));
    let checker = checker(&server.url);
    let (asking, inner) = (checker.clone(), ctx.clone());
    let targets = wait(&ctx, async move {
        let calls = (0..10).map(|_| asking.status(&inner));
        futures_util::future::join_all(calls).await
    })
    .expect("ten answers");
    assert!(targets.iter().all(|found| found.step.target == "1.2.0"));
    assert_eq!(server.asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_good_answer_holds_for_hours_and_a_failure_for_half_an_hour() {
    let clock = Arc::new(Time::default());
    let (_backend, ctx) = backend(clock.clone());
    for (server, hold) in [
        (serve("200 OK", index(), Duration::ZERO), 6 * 60 * 60),
        (serve("500 Broken", Vec::new(), Duration::ZERO), 30 * 60),
    ] {
        let checker = checker(&server.url);
        status(&ctx, &checker);
        clock.advance(Duration::from_secs(hold - 60));
        status(&ctx, &checker);
        assert_eq!(server.asked.load(Ordering::SeqCst), 1);
        clock.advance(Duration::from_secs(120));
        status(&ctx, &checker);
        assert_eq!(server.asked.load(Ordering::SeqCst), 2);
    }
}

#[test]
fn a_check_asks_again_inside_the_hold() {
    let server = serve("200 OK", index(), Duration::ZERO);
    let (_backend, ctx) = backend(Arc::new(SystemClock));
    let checker = checker(&server.url);
    status(&ctx, &checker);
    let (asking, inner) = (checker.clone(), ctx.clone());
    let checked = wait(&ctx, async move { asking.check(&inner).await.is_ok() });
    assert!(checked.expect("an answer"));
    assert_eq!(server.asked.load(Ordering::SeqCst), 2);
}

/// An installer over a stand-in `script`, served as the real one is.
struct Rig {
    installer: Arc<Installer>,
    folder: tempfile::TempDir,
}

impl Rig {
    fn new(script: impl FnOnce(&Path) -> String, wait_pid: u32) -> Self {
        let folder = tempfile::tempdir().expect("a folder");
        let body = format!("#!/bin/sh\n{INSTALL_CONTRACT}\n{}", script(folder.path()));
        let server = serve("200 OK", body.into_bytes(), Duration::ZERO);
        let installer = Arc::new(Installer::new(Target {
            running: "1.0.0".into(),
            agent: "test".into(),
            wait_pid,
            script_url: server.url,
            log: folder.path().join("logs/install.log"),
        }));
        Self { installer, folder }
    }

    fn stage(&self, ctx: &Ctx) -> Result<(), ServiceError> {
        let (installer, inner) = (self.installer.clone(), ctx.clone());
        wait(ctx, async move { installer.stage(&inner, "v9.9.9").await }).expect("an answer")
    }

    fn pid(&self, name: &str) -> rustix::process::Pid {
        let file: PathBuf = self.folder.path().join(name);
        let until = SystemClock.instant() + Duration::from_secs(5);
        loop {
            let read = std::fs::read_to_string(&file).unwrap_or_default();
            if let Some(pid) = read
                .trim()
                .parse()
                .ok()
                .and_then(rustix::process::Pid::from_raw)
            {
                return pid;
            }
            assert!(
                SystemClock.instant() < until,
                "no pid in {}",
                file.display()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn alive(pid: rustix::process::Pid) -> bool {
    // A dead child that nobody reaped yet still has its entry.
    std::fs::read_to_string(format!("/proc/{}/stat", pid.as_raw_nonzero()))
        .ok()
        .and_then(|stat| stat.rsplit(") ").next().map(|rest| !rest.starts_with('Z')))
        .unwrap_or_else(|| rustix::process::test_kill_process(pid).is_ok())
}

#[test]
fn a_staged_installer_lives_on_in_a_session_of_its_own() {
    let rig = Rig::new(
        |folder| {
            format!(
                "echo $$ > {0}/self\nprintf 'staged v9.9.9\\n' >&3\nexec 3>&-\nsleep 30\n",
                folder.display()
            )
        },
        1,
    );
    let (backend, ctx) = backend(Arc::new(SystemClock));
    rig.stage(&ctx).expect("staged");
    let pid = rig.pid("self");
    drop(backend);
    assert!(alive(pid), "the script outlives the backend");
    assert_eq!(rustix::process::getsid(Some(pid)).ok(), Some(pid));
    rustix::process::kill_process_group(pid, rustix::process::Signal::KILL).ok();
    let again = rig.installer.clone();
    let (_other, ctx) = self::backend(Arc::new(SystemClock));
    let inner = ctx.clone();
    let second = wait(&ctx, async move { again.stage(&inner, "v9.9.9").await }).expect("answer");
    assert_eq!(second.map_err(|e| e.code), Err("E_CONFLICT".to_owned()));
}

#[test]
fn the_installer_gets_the_pid_to_wait_for_and_the_tag_and_no_other_stage_counts() {
    let rig = Rig::new(
        |folder| {
            format!(
                "echo \"$@\" > {}/argv\nprintf 'staged v1.2.3\\n' >&3\n",
                folder.display()
            )
        },
        4242,
    );
    let (_backend, ctx) = backend(Arc::new(SystemClock));
    let error = rig.stage(&ctx).expect_err("another tag");
    assert!(
        error
            .message
            .contains("installer staged v1.2.3, want v9.9.9"),
        "{}",
        error.message
    );
    let argv = std::fs::read_to_string(rig.folder.path().join("argv")).expect("argv");
    assert_eq!(argv.trim(), "--wait-pid=4242 --notify-fd=3 --tag=v9.9.9");
}

#[test]
fn a_failed_script_tells_its_last_error_line() {
    let rig = Rig::new(|_| "echo 'ERROR: boom' >&2\necho after\nexit 1\n".into(), 1);
    let (_backend, ctx) = backend(Arc::new(SystemClock));
    let error = rig.stage(&ctx).expect_err("it failed");
    assert!(error.message.contains("ERROR: boom"), "{}", error.message);
    let log = std::fs::read_to_string(rig.folder.path().join("logs/install.log")).expect("log");
    assert!(
        log.starts_with("---- ") && log.contains("wait-pid=1 ----"),
        "{log}"
    );
    assert!(
        log.contains("after"),
        "what the script prints goes to the log: {log}"
    );
}

#[test]
fn a_cancel_ends_the_whole_group() {
    let rig = Rig::new(
        |folder| {
            format!(
                "echo $$ > {0}/self\nsleep 30 &\necho $! > {0}/child\nwait\n",
                folder.display()
            )
        },
        1,
    );
    let (_backend, ctx) = backend(Arc::new(SystemClock));
    let (installer, inner) = (rig.installer.clone(), ctx.clone());
    let (to, from) = std::sync::mpsc::channel();
    ctx.spawn("stage", async move {
        let code = installer.stage(&inner, "v9.9.9").await.map_err(|e| e.code);
        to.send(code).ok();
        Ok(())
    });
    let (own, child) = (rig.pid("self"), rig.pid("child"));
    rig.installer.cancel();
    let code = from.recv_timeout(Duration::from_secs(12)).expect("an end");
    assert_eq!(code, Err("E_CANCELLED".to_owned()));
    let until = SystemClock.instant() + Duration::from_secs(2);
    while alive(own) || alive(child) {
        assert!(SystemClock.instant() < until, "the group lives");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_script_over_the_limit_is_refused() {
    let rig = Rig::new(|_| "#".repeat(MAX_SCRIPT_BYTES), 1);
    let (_backend, ctx) = backend(Arc::new(SystemClock));
    let error = rig.stage(&ctx).expect_err("too long");
    assert!(error.message.contains("exceeds"), "{}", error.message);
}
