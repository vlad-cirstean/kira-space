//! What a child gets before it starts: an end with its parent, and a hang-up it can take.

use std::io;
use std::os::unix::process::CommandExt as _;
use std::process::Command;

/// Gives the child of `command` the default hang-up. A program started with SIGHUP ignored hands
/// that down through `exec`, and a shell would then not end when its terminal closes.
pub fn default_hangup(command: &mut Command) {
    let reset = || {
        // SAFETY: names a disposition of the system, no handler of ours.
        if unsafe { libc::signal(libc::SIGHUP, libc::SIG_DFL) } == libc::SIG_ERR {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    // SAFETY: between fork and exec the closure makes one async-signal-safe call and allocates
    // nothing.
    unsafe { command.pre_exec(reset) };
}

/// On Linux, SIGKILL reaches the child of `command` when the **thread** that started it ends, and
/// so also when this process dies. Start such a child only on a thread that lives as long as the
/// child may: a pool thread that ends idle would take the child with it. A parent that died before
/// the child asked is seen, and the start fails. macOS has no such signal, and nothing is set.
pub fn die_with_parent(command: &mut Command) {
    platform::die_with_parent(command);
}

#[cfg(target_os = "linux")]
mod platform {
    use std::io;
    use std::os::unix::process::CommandExt as _;
    use std::process::Command;

    use rustix::process::{Signal, getppid, set_parent_process_death_signal};

    pub(super) fn die_with_parent(command: &mut Command) {
        let parent = crate::procs::own();
        let arm = move || {
            set_parent_process_death_signal(Some(Signal::KILL))?;
            if getppid().map(|pid| pid.as_raw_nonzero().get()) != Some(parent) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            Ok(())
        };
        // SAFETY: between fork and exec the closure makes two system calls and allocates nothing.
        unsafe { command.pre_exec(arm) };
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use std::process::Command;

    pub(super) fn die_with_parent(_: &mut Command) {}
}
