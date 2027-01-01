//! A process that outlives the one that starts it. `run` kills its child when its caller ends.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Stdio;

use process_wrap::tokio::{CommandWrap, ProcessSession};
use rustix::process::Pid;

/// Starts `argv` in `dir` (own directory when none), in a session of its own, with null stdio and
/// this process's environment. Nothing kills or waits for it; the tokio runtime reaps it when it
/// ends first. Needs a tokio runtime.
pub fn start_detached(argv: &[OsString], dir: Option<&Path>) -> io::Result<Pid> {
    let Some((program, args)) = argv.split_first() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty argv"));
    };
    let mut wrapped = CommandWrap::with_new(program, |_| {});
    let command = wrapped.command_mut();
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    wrapped.wrap(ProcessSession);
    // The leader alone: tokio hands a dropped child that still runs to its reaper.
    let _starting = crate::start::lock();
    let child = wrapped.spawn()?.into_inner();
    child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .and_then(Pid::from_raw)
        .ok_or_else(|| io::Error::other("detached child has no pid"))
}
