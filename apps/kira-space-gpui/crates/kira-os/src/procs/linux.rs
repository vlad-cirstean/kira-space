//! Serves tests and development: the app ships on macOS.

use std::io;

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

pub(super) fn sample(pid: i32) -> Option<Reading> {
    let stat = Process::new(pid).ok()?.stat().ok()?;
    let ticks = procfs::ticks_per_second() as f64;
    Some(Reading {
        cpu_seconds: (stat.utime + stat.stime) as f64 / ticks,
        memory_bytes: stat.rss * procfs::page_size(),
        started: stat.starttime,
    })
}
