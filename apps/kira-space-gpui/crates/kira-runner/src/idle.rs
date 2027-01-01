//! `idle`, a host container's PID 1: it sleeps, reaps every child and ends on TERM or INT. It
//! knows no daemon version, so a runner update never touches it.

use std::io;

use rustix::process::{WaitOptions, wait};
use tokio::signal::unix::{SignalKind, signal};

use crate::{FAILED, complain};

pub(crate) async fn run() -> u8 {
    match sleep().await {
        Ok(()) => 0,
        Err(error) => {
            complain(format_args!("kira-runner: {error}"));
            FAILED
        }
    }
}

async fn sleep() -> io::Result<()> {
    let mut child = signal(SignalKind::child())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    loop {
        // Before the wait: a child may have ended before its signal was asked for.
        reap();
        tokio::select! {
            _ = child.recv() => {}
            _ = interrupt.recv() => return Ok(()),
            _ = terminate.recv() => return Ok(()),
        }
    }
}

fn reap() {
    // No child at all is an error, and ends this round like no ended child.
    while let Ok(Some(_)) = wait(WaitOptions::NOHANG) {}
}
