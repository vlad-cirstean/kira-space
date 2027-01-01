//! `trial-shell [login]` times the login shell question with the user's own shell and prints
//! variable names only. `trial-shell check` runs every process rule and prints one line each.

use std::collections::BTreeSet;
use std::process::{ExitCode, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pty_process::{OwnedReadPty, OwnedWritePty, Size};
use rustix::io::Errno;
use rustix::process::{Pid, Signal};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::time::{sleep, timeout};

type Outcome = Result<String, Box<dyn std::error::Error + Send + Sync>>;

const MARKER: &str = "__TRIAL_ENV__";
const PROBE_LIMIT: Duration = Duration::from_secs(5);
const DRAIN: Duration = Duration::from_millis(500);
const WAIT: Duration = Duration::from_secs(10);
const REAP: Duration = Duration::from_secs(2);

macro_rules! ensure {
    ($cond:expr, $($why:tt)+) => {
        if !$cond {
            return Err(format!($($why)+).into());
        }
    };
}

#[tokio::main]
async fn main() -> ExitCode {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "login".into());
    match mode.as_str() {
        "login" => owner_login().await,
        "check" => check().await,
        "orphan-parent" => orphan_parent().await,
        _ => {
            eprintln!("usage: trial-shell [login|check]");
            ExitCode::from(2)
        }
    }
}

fn report(name: &str, outcome: Outcome) -> bool {
    match outcome {
        Ok(detail) => {
            println!("PASS {name}: {detail}");
            true
        }
        Err(e) => {
            println!("FAIL {name}: {e}");
            false
        }
    }
}

async fn check() -> ExitCode {
    let mut ok = true;
    ok &= report("session and controlling terminal", session().await);
    ok &= report("Ctrl-C reaches the foreground job only", interrupt().await);
    ok &= report("resize signal and size", resize().await);
    ok &= report("closing the terminal ends a blocked read", close().await);
    ok &= report(
        "exit gives end of file after all output",
        exit_output().await,
    );
    ok &= report("group stop", group_stop().await);
    ok &= report("timeout with a grandchild on the pipe", held_pipe().await);
    ok &= report("parallel starts leak no descriptor", parallel().await);
    ok &= report("login shell question", login_shells().await);
    ok &= report("peer user id", peer_uid().await);
    // Fails on sysinfo's one second resolution on every platform. Printed, but kept out of the exit
    // code so that the job shows only new findings.
    report("process start time", start_time().await);
    ok &= report("orphan found and stopped", orphan().await);
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn pid_of(child: &Child) -> Option<Pid> {
    child.id().and_then(|id| Pid::from_raw(id.cast_signed()))
}

/// A child that leads its own session with a new terminal.
struct Term {
    read: OwnedReadPty,
    write: OwnedWritePty,
    child: Child,
    seen: String,
}

impl Term {
    fn spawn(program: &str, args: &[&str]) -> pty_process::Result<Self> {
        let (pty, pts) = pty_process::open()?;
        pty.resize(Size::new(30, 100))?;
        let child = pty_process::Command::new(program)
            .args(args)
            .kill_on_drop(true)
            .spawn(pts)?;
        let (read, write) = pty.into_split();
        Ok(Self {
            read,
            write,
            child,
            seen: String::new(),
        })
    }

    async fn expect(&mut self, needle: &str) -> Result<(), String> {
        let mut buf = [0u8; 4096];
        let deadline = tokio::time::Instant::now() + WAIT;
        while !self.seen.contains(needle) {
            match tokio::time::timeout_at(deadline, self.read.read(&mut buf)).await {
                Ok(Ok(n)) if n > 0 => self.seen.push_str(&String::from_utf8_lossy(&buf[..n])),
                _ => return Err(format!("no {needle:?} in {:?}", self.seen)),
            }
        }
        Ok(())
    }

    async fn send(&mut self, text: &str) -> std::io::Result<()> {
        self.write.write_all(text.as_bytes()).await
    }

    /// The number printed right after the last `prefix`.
    fn number(&self, prefix: &str) -> Option<Pid> {
        let rest = self.seen.rsplit(prefix).next()?;
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().and_then(Pid::from_raw)
    }
}

async fn session() -> Outcome {
    let mut t = Term::spawn("sh", &["-c", ": </dev/tty && echo HAS_TTY; sleep 5"])?;
    t.expect("HAS_TTY").await?;
    let pid = pid_of(&t.child).ok_or("child gone")?;
    let sid = rustix::process::getsid(Some(pid))?;
    ensure!(sid == pid, "session {sid:?}, child {pid:?}");
    Ok("child is its session leader and opens /dev/tty".into())
}

async fn interrupt() -> Outcome {
    let mut t = Term::spawn("bash", &["--norc", "--noprofile", "-i"])?;
    // A blank after `$!`: bash 3.2 reads `!'` as a history event.
    t.send("sleep 30 & echo BG=$! ':E'ND\n").await?;
    t.expect(":END").await?;
    let background = t.number("BG=").ok_or("no background id")?;
    t.send("echo GO''ING; sleep 40\n").await?;
    t.expect("GOING").await?;
    sleep(Duration::from_millis(500)).await;
    t.send("\u{3}").await?;
    sleep(Duration::from_millis(300)).await;
    t.send("echo RC=$?.\n").await?;
    t.expect("RC=130.").await?;
    let alive = rustix::process::test_kill_process(background);
    let _ = rustix::process::kill_process(background, Signal::KILL);
    ensure!(alive.is_ok(), "background job ended: {alive:?}");
    Ok("foreground job ended with 130, background job kept running".into())
}

async fn resize() -> Outcome {
    let script = "trap 'echo WINCH; stty size; exit 0' WINCH; echo READY; sleep 20 & wait";
    let mut t = Term::spawn("sh", &["-c", script])?;
    t.expect("READY").await?;
    t.write.resize(Size::new(40, 120))?;
    t.expect("WINCH").await?;
    t.expect("40 120").await?;
    Ok("SIGWINCH arrived, stty size shows 40 120".into())
}

async fn close() -> Outcome {
    let Term {
        mut read,
        write,
        mut child,
        ..
    } = Term::spawn("sleep", &["30"])?;
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let reader = tokio::spawn(async move {
        let mut buf = [0u8; 64];
        tokio::select! {
            _ = read.read(&mut buf) => "read returned",
            _ = stopped => "cancelled",
        }
    });
    sleep(Duration::from_millis(200)).await;
    ensure!(!reader.is_finished(), "read did not block");
    let at = Instant::now();
    drop(write);
    let _ = stop.send(());
    let how = timeout(WAIT, reader).await??;
    let status = timeout(WAIT, child.wait()).await??;
    let took = at.elapsed();
    ensure!(took < Duration::from_secs(1), "took {took:?}");
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    ensure!(
        signal == Some(Signal::HUP.as_raw()),
        "child status {status}"
    );
    Ok(format!("read {how}, child got SIGHUP, {took:?}"))
}

/// Reads until end of file, the error a terminal gives after its last holder left, or a silent gap
/// after the child exited. The flag tells whether the end was seen.
async fn drain_terminal(t: &mut Term) -> Result<(Vec<u8>, bool), String> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    let mut exited = false;
    loop {
        let limit = if exited { DRAIN } else { WAIT };
        tokio::select! {
            read = timeout(limit, t.read.read(&mut buf)) => match read {
                Ok(Ok(0)) => return Ok((out, true)),
                Ok(Ok(n)) => out.extend_from_slice(&buf[..n]),
                Ok(Err(e)) if e.raw_os_error() == Some(Errno::IO.raw_os_error()) => {
                    return Ok((out, true));
                }
                Ok(Err(e)) => return Err(e.to_string()),
                Err(_) if exited => return Ok((out, false)),
                Err(_) => return Err("child silent and still running".into()),
            },
            status = t.child.wait(), if !exited => {
                status.map_err(|e| e.to_string())?;
                exited = true;
            }
        }
    }
}

async fn exit_output() -> Outcome {
    for round in 0..50 {
        let mut t = Term::spawn("sh", &["-c", "seq 1 20000"])?;
        let (out, ended) = drain_terminal(&mut t).await?;
        let lines = out.iter().filter(|&&b| b == b'\n').count();
        ensure!(ended, "round {round}: no end of file");
        ensure!(lines == 20000, "round {round}: {lines} of 20000 lines");
    }
    let mut t = Term::spawn("sh", &["-c", "trap '' HUP; sleep 3 & echo HOLDER."])?;
    let at = Instant::now();
    let (out, ended) = drain_terminal(&mut t).await?;
    let took = at.elapsed();
    let text = String::from_utf8_lossy(&out);
    ensure!(text.contains("HOLDER."), "output lost: {text:?}");
    ensure!(took < Duration::from_secs(2), "drain took {took:?}");
    Ok(format!(
        "50 runs of 20000 lines complete; with a holder end of file seen: {ended}, {took:?}"
    ))
}

/// A group with no member left, or only zombies (which macOS reports as not permitted).
fn group_ended(group: Pid) -> bool {
    matches!(
        rustix::process::test_kill_process_group(group),
        Err(Errno::SRCH | Errno::PERM)
    )
}

async fn group_gone(group: Pid, child: &mut Child, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        let _ = child.try_wait();
        if group_ended(group) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(10)).await;
    }
}

/// Polite signal, grace, kill. Returns whether the kill was needed.
async fn stop_group(child: &mut Child, grace: Duration) -> Result<bool, String> {
    let Some(group) = pid_of(child) else {
        return Ok(false);
    };
    let signal = |s| match rustix::process::kill_process_group(group, s) {
        Ok(()) | Err(Errno::SRCH | Errno::PERM) => Ok(()),
        Err(e) => Err(e.to_string()),
    };
    signal(Signal::TERM)?;
    if group_gone(group, child, grace).await {
        return Ok(false);
    }
    signal(Signal::KILL)?;
    if group_gone(group, child, WAIT).await {
        return Ok(true);
    }
    Err("group still alive after SIGKILL".into())
}

fn piped(script: &str) -> std::io::Result<Child> {
    Command::new("bash")
        .args(["--norc", "--noprofile", "-c", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
}

async fn read_line(r: &mut (impl AsyncRead + Unpin)) -> std::io::Result<String> {
    let mut line = Vec::new();
    while !line.ends_with(b"\n") {
        line.push(timeout(WAIT, r.read_u8()).await??);
    }
    Ok(String::from_utf8_lossy(&line).trim().to_owned())
}

async fn group_stop() -> Outcome {
    let mut polite = piped("sleep 30 & sleep 30 & echo up; wait")?;
    read_line(polite.stdout.as_mut().ok_or("no pipe")?).await?;
    ensure!(
        !stop_group(&mut polite, Duration::from_secs(2)).await?,
        "a group that honours SIGTERM needed SIGKILL"
    );

    let mut deaf = piped("trap '' TERM; sleep 30 & a=$!; sleep 30 & echo $a $!; wait")?;
    let line = read_line(deaf.stdout.as_mut().ok_or("no pipe")?).await?;
    let group = pid_of(&deaf).ok_or("child gone")?;
    ensure!(
        stop_group(&mut deaf, Duration::from_millis(500)).await?,
        "a group that ignores SIGTERM ended without SIGKILL"
    );
    let answer = rustix::process::test_kill_process_group(group);
    let ended = Instant::now();
    let mut listed = 0;
    for pid in line.split_whitespace() {
        let pid = Pid::from_raw(pid.parse()?).ok_or("bad id")?;
        // A killed orphan stays listed until init reaps it. A survivor sleeps far past this bound.
        let mut first = true;
        while rustix::process::test_kill_process(pid) != Err(Errno::SRCH) {
            listed += usize::from(std::mem::take(&mut first));
            ensure!(
                ended.elapsed() < REAP,
                "grandchild {pid:?} still there {REAP:?} after the group ended"
            );
            sleep(Duration::from_millis(5)).await;
        }
    }
    Ok(format!(
        "SIGTERM alone, then SIGKILL after grace; grandchildren gone ({listed} still listed when the \
         group counted as ended, all reaped within {:?}; a group probe right after gives {answer:?})",
        ended.elapsed()
    ))
}

struct Collected {
    out: Vec<u8>,
    timed_out: bool,
    incomplete: bool,
}

/// Waits for `child` up to `limit`, then kills its group. The pipe is read for at most `DRAIN`
/// more, so a holder outside the group cannot keep the call open.
async fn collect(mut child: Child, limit: Duration) -> std::io::Result<Collected> {
    let mut pipe = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("no pipe"))?;
    let group = pid_of(&child);
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    let mut eof = false;
    let deadline = tokio::time::Instant::now() + limit;
    let waited = tokio::time::timeout_at(deadline, async {
        loop {
            tokio::select! {
                n = pipe.read(&mut buf), if !eof => match n? {
                    0 => eof = true,
                    n => out.extend_from_slice(&buf[..n]),
                },
                status = child.wait() => return status,
            }
        }
    })
    .await;
    let timed_out = waited.is_err();
    if let Ok(status) = waited {
        status?;
    } else {
        if let Some(group) = group {
            let _ = rustix::process::kill_process_group(group, Signal::KILL);
        }
        child.wait().await?;
    }
    while !eof {
        match timeout(DRAIN, pipe.read(&mut buf)).await {
            Ok(n) => match n? {
                0 => eof = true,
                n => out.extend_from_slice(&buf[..n]),
            },
            Err(_) => break,
        }
    }
    Ok(Collected {
        out,
        timed_out,
        incomplete: timed_out || !eof,
    })
}

async fn held_pipe() -> Outcome {
    let limit = Duration::from_secs(1);
    let mut took = Vec::new();
    // `set -m` puts the grandchild in its own group, out of reach of the group kill.
    for (script, escapes) in [
        ("echo start; sleep 20 & sleep 20", false),
        ("set -m; sleep 20 & echo $!; sleep 20", true),
    ] {
        let at = Instant::now();
        let got = collect(piped(script)?, limit).await?;
        let elapsed = at.elapsed();
        took.push(elapsed);
        let text = String::from_utf8_lossy(&got.out).into_owned();
        if escapes && let Some(pid) = text.trim().parse().ok().and_then(Pid::from_raw) {
            let _ = rustix::process::kill_process_group(pid, Signal::KILL);
        }
        ensure!(got.timed_out && got.incomplete, "not marked incomplete");
        ensure!(!text.is_empty(), "output before the timeout lost");
        ensure!(elapsed < limit + 3 * DRAIN, "took {elapsed:?}");
    }
    Ok(format!("returned and marked incomplete after {took:?}"))
}

/// The descriptors a child started on a new terminal sees.
async fn child_descriptors(lock: Option<&tokio::sync::Mutex<()>>) -> Result<BTreeSet<u32>, String> {
    let held = match lock {
        Some(l) => Some(l.lock().await),
        None => None,
    };
    let (pty, pts) = pty_process::open().map_err(|e| e.to_string())?;
    let child = pty_process::Command::new("ls")
        .args(["-1", "/dev/fd"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn(pts)
        .map_err(|e| e.to_string())?;
    drop(held);
    let got = collect(child, WAIT).await.map_err(|e| e.to_string())?;
    drop(pty);
    Ok(String::from_utf8_lossy(&got.out)
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect())
}

async fn leaking_starts(base: &Arc<BTreeSet<u32>>, locked: bool) -> Result<usize, String> {
    let lock = Arc::new(tokio::sync::Mutex::new(()));
    let gate = Arc::new(tokio::sync::Semaphore::new(100));
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..1000 {
        let (lock, gate, base) = (lock.clone(), gate.clone(), base.clone());
        set.spawn(async move {
            let _slot = gate.acquire_owned().await.map_err(|e| e.to_string())?;
            let fds = child_descriptors(locked.then_some(&*lock)).await?;
            if fds.is_empty() {
                return Err("child listed nothing".to_owned());
            }
            Ok(!fds.is_subset(&base))
        });
    }
    let mut leaking = 0;
    while let Some(done) = set.join_next().await {
        leaking += usize::from(done.map_err(|e| e.to_string())??);
    }
    Ok(leaking)
}

async fn parallel() -> Outcome {
    let base = Arc::new(child_descriptors(None).await?);
    let unlocked = leaking_starts(&base, false).await?;
    let locked = leaking_starts(&base, true).await?;
    ensure!(
        locked == 0,
        "{locked} of 1000 children got a foreign descriptor with the start lock"
    );
    Ok(format!(
        "0 of 1000 with the start lock, {unlocked} of 1000 without it"
    ))
}

struct Answer {
    names: Vec<String>,
    took: Duration,
}

/// Asks `shell` for its login environment. The throwaway terminal only gives the shell a session
/// of its own; its input is never written, so a read from it ends at the time limit.
async fn login_environment(
    shell: &str,
    script: &str,
    home: Option<&std::path::Path>,
    errors: Stdio,
    limit: Duration,
) -> Result<Answer, String> {
    let at = Instant::now();
    let (mut pty, pts) = pty_process::open().map_err(|e| e.to_string())?;
    let mut cmd = pty_process::Command::new(shell)
        .args(["-l", "-i", "-c", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(errors)
        .kill_on_drop(true);
    if let Some(home) = home {
        cmd = cmd.env("HOME", home).env("ZDOTDIR", home);
    }
    let child = cmd.spawn(pts).map_err(|e| e.to_string())?;
    let got = collect(child, limit).await.map_err(|e| e.to_string())?;
    if got.timed_out {
        let mut shown = Vec::new();
        let _ = timeout(DRAIN, pty.read_to_end(&mut shown)).await;
        let marker = String::from_utf8_lossy(&got.out).contains(MARKER);
        return Err(format!(
            "no answer within {limit:?}; script ran: {marker}; on the terminal: {:?}",
            tail(&shown)
        ));
    }
    drop(pty);
    let text = String::from_utf8_lossy(&got.out);
    let (_, env) = text
        .split_once(&format!("{MARKER}\0"))
        .ok_or("no marker in the answer")?;
    let names = env
        .split('\0')
        .filter_map(|kv| Some(kv.split_once('=')?.0.to_owned()))
        .collect();
    Ok(Answer {
        names,
        took: at.elapsed(),
    })
}

/// The end of what a shell wrote.
fn tail(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(600)..]).into_owned()
}

fn probe_script() -> String {
    format!("printf '{MARKER}\\0'; env -0")
}

async fn owner_login() -> ExitCode {
    let Ok(shell) = std::env::var("SHELL") else {
        eprintln!("SHELL is not set");
        return ExitCode::FAILURE;
    };
    let script = probe_script();
    let asked = login_environment(&shell, &script, None, Stdio::null(), PROBE_LIMIT);
    match asked.await {
        Ok(answer) => {
            println!("answered in {} ms", answer.took.as_millis());
            for name in answer.names {
                println!("{name}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("{e}");
            ExitCode::FAILURE
        }
    }
}

async fn login_shells() -> Outcome {
    let home = std::env::temp_dir().join(format!("trial-shell-{}", std::process::id()));
    std::fs::create_dir_all(&home)?;
    let outcome = login_shells_in(&home).await;
    std::fs::remove_dir_all(&home)?;
    outcome
}

async fn login_shells_in(home: &std::path::Path) -> Outcome {
    for file in [".bash_profile", ".zprofile"] {
        std::fs::write(home.join(file), "export TRIAL_FROM_PROFILE=1\n")?;
    }
    let mut done = Vec::new();
    let mut missing = Vec::new();
    for shell in ["bash", "zsh"] {
        if Command::new(shell)
            .args(["-c", ":"])
            .status()
            .await
            .is_err()
        {
            missing.push(shell);
            continue;
        }
        // A file, not a pipe: the shell sees no terminal on it either way, and the made-up home
        // keeps the owner's values out of it.
        let log = home.join(format!("{shell}.stderr"));
        let errors = Stdio::from(std::fs::File::create(&log)?);
        let answer = login_environment(shell, &probe_script(), Some(home), errors, PROBE_LIMIT)
            .await
            .map_err(|e| {
                let errors = std::fs::read(&log).unwrap_or_default();
                format!("{shell}: {e}; on standard error: {:?}", tail(&errors))
            })?;
        ensure!(
            answer.names.iter().any(|n| n == "TRIAL_FROM_PROFILE"),
            "{shell}: profile not read"
        );
        let asks = "read x </dev/tty; echo never";
        let at = Instant::now();
        let limit = Duration::from_secs(1);
        let asked = login_environment(shell, asks, Some(home), Stdio::null(), limit).await;
        let took = at.elapsed();
        ensure!(
            asked.is_err(),
            "{shell}: a terminal read produced an answer"
        );
        ensure!(took < Duration::from_secs(3), "{shell}: took {took:?}");
        done.push(format!("{shell} answered in {:?}", answer.took));
    }
    ensure!(
        missing.is_empty(),
        "not installed: {missing:?}; passed: {done:?}"
    );
    Ok(format!("{done:?}; a terminal read ends at the limit"))
}

async fn peer_uid() -> Outcome {
    let path = std::env::temp_dir().join(format!("trial-shell-{}.sock", std::process::id()));
    let listener = tokio::net::UnixListener::bind(&path)?;
    let client = tokio::net::UnixStream::connect(&path).await;
    let accepted = listener.accept().await;
    std::fs::remove_file(&path)?;
    let (server, client) = (accepted?.0, client?);
    let own = rustix::process::getuid().as_raw();
    for side in [&server, &client] {
        let uid = side.peer_cred()?.uid();
        ensure!(uid == own, "peer {uid}, own {own}");
    }
    Ok("both ends report this user".into())
}

fn started_at(pid: u32) -> Option<u64> {
    let pid = sysinfo::Pid::from_u32(pid);
    let mut system = sysinfo::System::new().ok()?;
    system.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    system.process(pid).map(sysinfo::Process::start_time)
}

async fn start_time() -> Outcome {
    let first = piped("sleep 5")?;
    let twin = piped("sleep 5")?;
    let one = started_at(first.id().ok_or("gone")?).ok_or("not listed")?;
    ensure!(
        started_at(first.id().ok_or("gone")?) == Some(one),
        "two reads differ"
    );
    let near = started_at(twin.id().ok_or("gone")?).ok_or("not listed")?;
    sleep(Duration::from_millis(1100)).await;
    let later = piped("sleep 5")?;
    let later = started_at(later.id().ok_or("gone")?).ok_or("not listed")?;
    ensure!(later != one, "same value 1.1 s apart");
    // The resolution decides whether a reused id can carry the old value.
    ensure!(
        near != one,
        "stable across reads and different 1.1 s apart, but one second resolution: two processes \
         started together both read {one}, so an id reused within that second looks unchanged"
    );
    Ok("stable across reads, differs between processes".into())
}

async fn orphan_parent() -> ExitCode {
    match piped("sleep 30") {
        Ok(mut child) => {
            println!("{}", child.id().unwrap_or_default());
            // Not reaped on kill: the check kills this process outright.
            let _ = child.wait().await;
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

async fn orphan() -> Outcome {
    let mut parent = Command::new(std::env::current_exe()?)
        .arg("orphan-parent")
        .stdout(Stdio::piped())
        .spawn()?;
    let id: u32 = read_line(parent.stdout.as_mut().ok_or("no pipe")?)
        .await?
        .parse()?;
    let started = started_at(id).ok_or("child not listed")?;
    parent.kill().await?;
    ensure!(
        started_at(id) == Some(started),
        "child not found by id and start time"
    );
    let group = Pid::from_raw(id.cast_signed()).ok_or("bad id")?;
    rustix::process::kill_process_group(group, Signal::KILL)?;
    let deadline = Instant::now() + WAIT;
    while started_at(id) == Some(started) && !group_ended(group) {
        ensure!(Instant::now() < deadline, "orphan still alive");
        sleep(Duration::from_millis(10)).await;
    }
    Ok("child outlived its killed parent, matched by id and start time, stopped".into())
}
