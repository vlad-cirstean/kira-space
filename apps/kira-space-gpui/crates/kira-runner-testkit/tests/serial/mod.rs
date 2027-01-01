//! One live test at a time per binary, each on a runtime of its own, so that the descriptor count
//! it leaves behind is its own.

use std::ffi::OsString;
use std::sync::{Mutex, Once};
use std::time::Duration;

use kira_base::sync::lock;
use kira_process::{Group, Kill, Options, Sink, Stdin, own_env, run};
use kira_runner_testkit::proc::open_fds;
use tokio::runtime::{Builder, Runtime};
use tokio_util::sync::CancellationToken;

static ONE: Mutex<()> = Mutex::new(());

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
        runtime().block_on(async {
            let argv: Vec<OsString> = vec!["true".into()];
            let options = Options {
                dir: None,
                env: own_env(),
                group: Group::Group,
                stdin: Stdin::Null,
                stdout: Sink::Null,
                stderr: Sink::Null,
                timeout: Some(Duration::from_secs(10)),
                grace: Duration::from_secs(1),
                kill: Kill::Term,
                on_start: None,
            };
            run(&CancellationToken::new(), &argv, options)
                .await
                .expect("true");
        });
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
