use std::ffi::OsString;
use std::io::pipe;
use std::os::fd::OwnedFd;
use std::time::Duration;

use tokio::io::AsyncReadExt as _;
use tokio::net::unix::pipe::Receiver;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use super::*;

fn argv(script: &str) -> Vec<OsString> {
    ["/bin/sh", "-c", script].map(OsString::from).to_vec()
}

fn options<'a>() -> Options<'a> {
    Options {
        dir: None,
        env: own_env(),
        group: Group::Session,
        stdin: Stdin::Null,
        stdout: Sink::Null,
        stderr: Sink::Null,
        timeout: Some(Duration::from_secs(60)),
        grace: Duration::from_millis(100),
        kill: Kill::Term,
        on_start: None,
    }
}

fn events() -> Vec<&'static str> {
    EVENTS.with_borrow_mut(std::mem::take)
}

/// A line sink, and what resolves at its first line.
fn first_line() -> (impl FnMut(&[u8]) + Send, oneshot::Receiver<()>) {
    let (ready, started) = oneshot::channel();
    let mut ready = Some(ready);
    let on_line = move |_: &[u8]| {
        if let Some(ready) = ready.take() {
            ready.send(()).ok();
        }
    };
    (on_line, started)
}

#[tokio::test]
async fn kills_the_group_before_done() {
    events();
    let mut run_options = options();
    run_options.timeout = Some(Duration::from_millis(100));
    run_options.on_start = Some(Box::new(|_| Box::new(())));
    let exit = run(
        &CancellationToken::new(),
        &argv(r#"trap "" TERM; sleep 5"#),
        run_options,
    )
    .await
    .expect("run");
    assert!(exit.timed_out && !exit.cancelled, "{exit:?}");
    let events = events();
    assert!(
        events.ends_with(&["final-kill", "done"]),
        "events = {events:?}"
    );
}

#[tokio::test]
async fn cancel_after_clean_exit_leaves_no_escalation() {
    events();
    let cancel = CancellationToken::new();
    let (mut on_line, started) = first_line();
    let mut run_options = options();
    run_options.group = Group::Group;
    run_options.stdout = Sink::Each(&mut on_line);
    run_options.grace = Duration::from_secs(30);
    let script = argv("echo ready; exec sleep 30");
    let (exit, ()) = tokio::join!(run(&cancel, &script, run_options), async {
        started.await.expect("ready");
        cancel.cancel();
    });
    let exit = exit.expect("run");
    assert!(exit.cancelled, "{exit:?}");
    assert_eq!(events(), ["stop", "final-kill", "done"]);
}

#[tokio::test]
async fn dropped_run_kills_the_group() {
    let (held, write) = pipe().expect("pipe");
    let (mut on_line, started) = first_line();
    let mut run_options = options();
    run_options.stdout = Sink::Each(&mut on_line);
    // The grandchild alone holds the file: its end is the proof that the group died.
    run_options.stderr = Sink::File(File::from(OwnedFd::from(write)));
    let cancel = CancellationToken::new();
    let script = argv(r#"(trap "" TERM; exec sleep 30) >/dev/null & echo ready; wait"#);
    {
        let running = run(&cancel, &script, run_options);
        tokio::select! {
            exit = running => panic!("ended: {exit:?}"),
            ready = started => ready.expect("ready"),
        }
    }
    let mut held = Receiver::from_owned_fd(OwnedFd::from(held)).expect("pipe end");
    held.read_to_end(&mut Vec::new())
        .await
        .expect("end of file");
}

#[tokio::test]
async fn a_holder_of_stdout_gives_incomplete_with_the_real_exit_code() {
    let mut out = Vec::new();
    let mut keep = |bytes: &[u8]| out.extend_from_slice(bytes);
    let mut run_options = options();
    run_options.group = Group::Group;
    run_options.stdout = Sink::Each(&mut keep);
    let exit = run(
        &CancellationToken::new(),
        &argv("sleep 30 & echo $!; exit 3"),
        run_options,
    )
    .await
    .expect("run");
    assert!(exit.incomplete, "{exit:?}");
    assert_eq!(exit.code, 3);
    let holder: i32 = String::from_utf8_lossy(&out).trim().parse().expect("pid");
    if let Some(holder) = Pid::from_raw(holder) {
        rustix::process::kill_process(holder, Signal::KILL).ok();
    }
}
