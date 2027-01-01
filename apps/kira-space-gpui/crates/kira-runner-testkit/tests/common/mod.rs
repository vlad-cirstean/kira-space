//! Runs one case on a runtime of its own, one case at a time, and checks that it gave back every
//! file descriptor.

use std::sync::{Mutex, Once};

use kira_base::sync::lock;
use kira_runner_testkit::proc::open_fds;
use kira_runner_testkit::program::{Kind, runner};
use tokio::runtime::{Builder, Runtime};

static SERIAL: Mutex<()> = Mutex::new(());
static WARM: Once = Once::new();

fn runtime() -> Runtime {
    Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("runtime")
}

pub(crate) fn case(body: impl Future<Output = ()>) {
    let _one = lock(&SERIAL);
    // The first child process opens what the runtime keeps for the life of this process.
    WARM.call_once(|| {
        runtime()
            .block_on(runner(Kind::SuitePeer))
            .expect("build suitepeer");
    });
    let before = open_fds().expect("fds");
    let runtime = runtime();
    runtime.block_on(body);
    drop(runtime);
    let after = open_fds().expect("fds");
    assert!(
        after <= before,
        "file descriptors: {before} before, {after} after"
    );
}
