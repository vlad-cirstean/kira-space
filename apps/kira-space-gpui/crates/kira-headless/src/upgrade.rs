//! The upgrade of a home without a backend, and the test option that cuts one short.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use kira_assembly::Seams;
use rustix::process::{Signal, getpid, kill_process};

use crate::options::{self, Upgrade};

type Upgraded = Arc<dyn Fn(&str) + Send + Sync>;

/// Kills the program, as a crash would, after the point the options name.
pub(crate) fn stop_after(asked: &Upgrade) -> Upgraded {
    let stop = asked.stop_after.clone();
    Arc::new(move |point| {
        if point == stop {
            // It does not return; a failure leaves the upgrade to go on.
            kill_process(getpid(), Signal::KILL).ok();
        }
    })
}

/// `upgrade --home <folder>`: exit 0, 1 with why on stderr, 2 for wrong arguments.
pub(crate) fn command(mut args: impl Iterator<Item = OsString>) -> ExitCode {
    let home = match (args.next(), args.next(), args.next()) {
        (Some(flag), Some(home), None) if flag == "--home" => PathBuf::from(home),
        _ => return crate::exit(Err((2, "kira-headless: upgrade --home <folder>".into()))),
    };
    let ran = options::read()
        .map_err(|why| (2, why))
        .and_then(|document| {
            let seams = Seams {
                upgraded: stop_after(&document.upgrade),
                ..Seams::default()
            };
            match kira_assembly::open(&home, crate::VERSION, &seams) {
                Ok(_) => Ok(()),
                Err(error) => Err((1, error.to_string())),
            }
        });
    crate::exit(ran)
}
