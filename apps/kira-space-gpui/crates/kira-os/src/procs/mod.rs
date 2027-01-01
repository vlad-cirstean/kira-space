//! The processes of the machine and what each uses: `libproc` on macOS, `/proc` elsewhere.

use std::io;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(not(target_os = "macos"))]
#[path = "linux.rs"]
mod platform;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub pid: i32,
    pub parent: i32,
    /// Empty when the system does not give it.
    pub exe: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// User and system time since the process started.
    pub cpu_seconds: f64,
    /// The footprint Activity Monitor shows on macOS; resident size where that is refused.
    pub memory_bytes: u64,
    /// Start time in ticks of the system: with the pid, it names one process.
    pub started: u64,
}

/// Every process of the machine.
pub fn list() -> io::Result<Vec<Entry>> {
    platform::list()
}

/// The parent of `pid`. `None` when the process is gone or cannot be read.
pub fn parent(pid: i32) -> Option<i32> {
    platform::parent(pid)
}

/// `None` when the process is gone or cannot be read.
pub fn sample(pid: i32) -> Option<Reading> {
    platform::sample(pid)
}

/// When `pid` started, in milliseconds since the Unix epoch: with the pid it names one process
/// also over a restart of this one. `None` when the process is gone or cannot be read.
pub fn start_ms(pid: i32) -> Option<i64> {
    platform::start_ms(pid)
}

/// The working folder of `pid`. `None` when the process is gone or cannot be read.
pub fn folder(pid: i32) -> Option<PathBuf> {
    platform::folder(pid)
}

/// This process's id.
pub fn own() -> i32 {
    std::process::id().cast_signed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_listed_and_its_cpu_time_grows() {
        let listed = list().expect("process list");
        assert!(
            listed
                .iter()
                .any(|entry| entry.pid == own() && !entry.exe.is_empty())
        );

        let above = parent(own()).expect("own parent");
        assert!(
            listed
                .iter()
                .any(|entry| entry.pid == own() && entry.parent == above)
        );

        let before = sample(own()).expect("own reading");
        let mut after = before;
        // Spins until the figure moves: a bound on rounds, not on time.
        let mut rounds = 0;
        while after.cpu_seconds - before.cpu_seconds < 0.2 && rounds < 10_000 {
            let mut spins = 0_u64;
            while spins < 1_000_000 {
                spins = std::hint::black_box(spins + 1);
            }
            after = sample(own()).expect("own reading");
            rounds += 1;
        }
        assert_eq!(before.started, after.started);
        assert!(after.memory_bytes > 0);
        let used = after.cpu_seconds - before.cpu_seconds;
        assert!((0.2..60.0).contains(&used), "cpu seconds used: {used}");
    }
}
