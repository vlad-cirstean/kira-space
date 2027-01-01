use std::io;

use tokio::process::Command;

/// Starts the child in a session of its own, so that it grabs no terminal and one signal reaches
/// what it forks.
#[expect(unsafe_code, reason = "std's `setsid` is unstable")]
pub(super) fn own_session(command: &mut Command) {
    // SAFETY: the closure runs between fork and exec. It makes one system call, allocates nothing
    // and takes no lock.
    unsafe {
        command.pre_exec(|| rustix::process::setsid().map(drop).map_err(io::Error::from));
    }
}
