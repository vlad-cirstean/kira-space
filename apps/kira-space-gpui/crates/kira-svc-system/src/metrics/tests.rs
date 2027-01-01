use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::ZonedDateTime;
use kira_base::clock::SystemClock;
use kira_base::sync::lock;

use super::*;

fn reading(cpu_seconds: f64, started: u64) -> Reading {
    Reading {
        cpu_seconds,
        memory_bytes: 100,
        started,
    }
}

fn readings(of: &[(i32, f64, u64)]) -> HashMap<i32, Reading> {
    of.iter()
        .map(|&(pid, cpu, started)| (pid, reading(cpu, started)))
        .collect()
}

#[test]
fn cpu_is_the_use_since_the_last_reading_over_all_processors() {
    let one = |before, now, processors| percent(&readings(before), &readings(now), 1.0, processors);
    assert_eq!(one(&[(1, 1.0, 5)], &[(1, 1.5, 5)], 1), 50.0);
    // A reused pid, a new pid, and no processor or time to divide by.
    assert_eq!(one(&[(1, 100.0, 5)], &[(1, 0.1, 9)], 1), 0.0);
    assert_eq!(one(&[], &[(2, 300.0, 7)], 1), 0.0);
    assert_eq!(one(&[(1, 1.0, 5)], &[(1, 2.0, 5)], 0), 0.0);
    assert_eq!(
        percent(&readings(&[(1, 1.0, 5)]), &readings(&[(1, 2.0, 5)]), 0.0, 1),
        0.0
    );
    assert_eq!(
        one(&[(1, 0.0, 1), (2, 0.0, 2)], &[(1, 1.0, 1), (2, 1.0, 2)], 4),
        50.0
    );
    // A counter that ran backwards takes nothing from another pid.
    assert_eq!(
        one(&[(1, 10.0, 5), (2, 0.0, 6)], &[(1, 8.0, 5), (2, 1.0, 6)], 4),
        25.0
    );
    assert_eq!(one(&[(1, 0.0, 1)], &[(1, 1000.0, 1)], 1), 100.0);
}

fn entry(pid: i32, parent: i32, exe: &str) -> Entry {
    Entry {
        pid,
        parent,
        exe: exe.to_owned(),
    }
}

#[test]
fn each_process_is_in_one_group() {
    let sorted = |mut found: Vec<i32>| {
        found.sort_unstable();
        found
    };
    let check = |entries: &[Entry], agents: &[i32], scripts: &[i32], want: [&[i32]; 3]| {
        let groups = group(entries, 1, &["kira-runner".to_owned()], agents, scripts);
        let found = [groups.app, groups.agents, groups.scripts].map(sorted);
        assert_eq!(found, want.map(<[i32]>::to_vec), "{entries:?}");
    };
    // Depth three, and a root that is gone.
    let deep = [
        entry(10, 9, "/bin/zsh"),
        entry(11, 10, ""),
        entry(12, 11, "/bin/node"),
        entry(13, 12, "/bin/sh"),
        entry(99, 9, "/bin/other"),
    ];
    check(&deep, &[10, 555], &[], [&[], &[10, 11, 12, 13], &[]]);
    // A parent cycle ends.
    let cycle = [entry(30, 31, "/bin/a"), entry(31, 30, "/bin/b")];
    check(&cycle, &[30], &[], [&[], &[30, 31], &[]]);
    // The app is its own tree and the runner, wherever the runner hangs; agents and scripts keep
    // theirs, even inside the app's tree, and an agent inside a script stays an agent.
    let tree = [
        entry(
            1,
            0,
            "/Applications/Kira Space.app/Contents/MacOS/Kira Space",
        ),
        entry(2, 1, "/bin/helper"),
        entry(3, 2, ""),
        entry(40, 9, "/Users/u/.kira-space/bin/kira-runner"),
        entry(50, 1, "/bin/sh"),
        entry(51, 50, "/bin/claude"),
        entry(52, 51, "/usr/bin/bwrap"),
        entry(53, 50, "/bin/sleep"),
        entry(60, 1, "/bin/zsh"),
        entry(61, 60, "/bin/sh"),
        entry(90, 9, "/Applications/Other.app/Kira Space"),
    ];
    check(
        &tree,
        &[51, 60],
        &[50, 61],
        [&[1, 2, 3, 40], &[51, 52, 60, 61], &[50, 53]],
    );
}

struct Time {
    at: Mutex<Instant>,
}

impl Clock for Time {
    fn now(&self) -> ZonedDateTime {
        ZonedDateTime::default()
    }

    fn instant(&self) -> Instant {
        *lock(&self.at)
    }
}

#[derive(Default)]
struct Fake {
    entries: Vec<Entry>,
    readings: Arc<Mutex<HashMap<i32, Reading>>>,
    asked: Arc<Mutex<Vec<i32>>>,
}

impl Probe for Fake {
    fn list(&self) -> io::Result<Vec<Entry>> {
        Ok(self.entries.clone())
    }

    fn sample(&self, pid: i32) -> Option<Reading> {
        lock(&self.asked).push(pid);
        lock(&self.readings).get(&pid).copied()
    }
}

#[test]
fn a_sample_reads_each_pid_once_and_drops_one_that_fails() {
    let fake = Fake {
        entries: vec![entry(1, 0, "/app"), entry(2, 9, "/agent"), entry(3, 2, "")],
        ..Fake::default()
    };
    let (readings, asked) = (fake.readings.clone(), fake.asked.clone());
    *lock(&readings) = self::readings(&[(1, 1.0, 1), (2, 1.0, 2)]);
    let time = Arc::new(Time {
        at: Mutex::new(SystemClock.instant()),
    });
    let mut sampler = Sampler::new(Box::new(fake), time.clone(), 1, Vec::new());
    sampler.processors = 1;

    let first = sampler.sample(&[2], &[]).expect("sample");
    assert_eq!(first.cpu_percent, 0.0);
    assert_eq!((first.process_count, first.memory_bytes), (2, 200));
    let mut asked_pids = lock(&asked).clone();
    asked_pids.sort_unstable();
    assert_eq!(asked_pids, [1, 2, 3]);

    *lock(&time.at) += Duration::from_secs(5);
    *lock(&readings) = self::readings(&[(1, 2.0, 1), (2, 3.0, 2), (3, 500.0, 3)]);
    let second = sampler.sample(&[2], &[]).expect("sample");
    assert_eq!(second.app.cpu_percent, 20.0);
    // The pid that could not be read before has no figure yet.
    assert_eq!(second.agents.cpu_percent, 40.0);
    assert_eq!(second.cpu_percent, 60.0);
    assert_eq!(second.process_count, 3);
}
