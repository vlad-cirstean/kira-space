//! Serves tests and development: the app ships on macOS.

use std::io;
use std::path::PathBuf;

use procfs::process::{Process, all_processes};

use super::{Entry, Reading};

pub(super) fn list() -> io::Result<Vec<Entry>> {
    let processes = all_processes().map_err(io::Error::other)?;
    // A process that ends while it is read drops out.
    Ok(processes
        .filter_map(Result::ok)
        .filter_map(|process| {
            let stat = process.stat().ok()?;
            let exe = process.exe().ok();
            Some(Entry {
                pid: stat.pid,
                parent: stat.ppid,
                exe: exe.map_or_else(String::new, |path| path.to_string_lossy().into_owned()),
            })
        })
        .collect())
}

pub(super) fn parent(pid: i32) -> Option<i32> {
    Some(Process::new(pid).ok()?.stat().ok()?.ppid)
}

pub(super) fn folder(pid: i32) -> Option<PathBuf> {
    Process::new(pid).ok()?.cwd().ok()
}

/// Boot time plus start ticks: a step of the system clock moves the result.
pub(super) fn start_ms(pid: i32) -> Option<i64> {
    let stat = Process::new(pid).ok()?.stat().ok()?;
    let since_boot = stat.starttime.saturating_mul(1000) / procfs::ticks_per_second();
    let boot = procfs::boot_time_secs().ok()?.saturating_mul(1000);
    i64::try_from(boot.saturating_add(since_boot)).ok()
}

pub(super) fn sample(pid: i32) -> Option<Reading> {
    let stat = Process::new(pid).ok()?.stat().ok()?;
    let ticks = procfs::ticks_per_second() as f64;
    Some(Reading {
        cpu_seconds: (stat.utime + stat.stime) as f64 / ticks,
        memory_bytes: stat.rss * procfs::page_size(),
        started: stat.starttime,
    })
}
