//! What every live test runs on: one test at a time per binary, each on a runtime of its own, so
//! that the descriptor count it leaves behind is its own; and a program run to its end.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Mutex, Once};
use std::time::Duration;

use kira_base::sync::lock;
use kira_process::{Env, Group, Kill, Options, Sink, Stdin, own_env, run};
use kira_runner_testkit::proc::open_fds;
use tokio::runtime::{Builder, Runtime};
use tokio_util::sync::CancellationToken;

static ONE: Mutex<()> = Mutex::new(());
const PROGRAM_LIMIT: Duration = Duration::from_secs(60);

/// A program run to its end: its exit code and what it wrote to each stream.
pub(crate) async fn capture(
    argv: &[OsString],
    dir: Option<&Path>,
    env: Env,
) -> (i32, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut keep_out = |bytes: &[u8]| out.extend_from_slice(bytes);
    let mut keep_err = |bytes: &[u8]| err.extend_from_slice(bytes);
    let options = Options {
        dir,
        env,
        group: Group::Group,
        stdin: Stdin::Null,
        stdout: Sink::Each(&mut keep_out),
        stderr: Sink::Each(&mut keep_err),
        timeout: Some(PROGRAM_LIMIT),
        grace: Duration::from_secs(1),
        kill: Kill::Term,
        on_start: None,
    };
    let exit = run(&CancellationToken::new(), argv, options)
        .await
        .expect("the program runs");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    (exit.code, text(&out), text(&err))
}

fn runtime() -> Runtime {
    Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime")
}

/// The first child of a process leaves descriptors open for good: the signal pipe.
fn warm_up() {
    static WARM: Once = Once::new();
    WARM.call_once(|| {
        runtime().block_on(capture(&["true".into()], None, own_env()));
    });
}

/// Runs `body` and fails when it leaves a descriptor open.
pub(crate) fn test(body: impl AsyncFnOnce()) {
    let _one = lock(&ONE);
    warm_up();
    let before = open_fds().expect("descriptors");
    let runtime = runtime();
    runtime.block_on(body());
    drop(runtime);
    let after = open_fds().expect("descriptors");
    assert!(
        after <= before,
        "{after} descriptors open, {before} at the start"
    );
}
