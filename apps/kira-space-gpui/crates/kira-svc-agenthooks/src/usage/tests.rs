use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use kira_base::clock::{Clock, ManualClock, SystemClock};

use super::*;

struct Bed {
    usage: AgentUsage,
    clock: Arc<ManualClock>,
    on: Arc<AtomicBool>,
    noticed: Arc<AtomicUsize>,
}

fn bed(path: &Path) -> Bed {
    let clock = ManualClock::new();
    let on = Arc::new(AtomicBool::new(true));
    let noticed = Arc::new(AtomicUsize::new(0));
    let (enabled, count) = (Arc::clone(&on), Arc::clone(&noticed));
    let usage = AgentUsage::load(Options {
        enabled: Box::new(move || enabled.load(Ordering::SeqCst)),
        path: path.to_owned(),
        clock: clock.clone(),
        changed: Box::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    });
    Bed {
        usage,
        clock,
        on,
        noticed,
    }
}

fn reload(path: &Path) -> AgentUsage {
    bed(path).usage
}

fn five(used_percent: f64, resets_at: i64) -> RateLimits {
    RateLimits {
        five_hour: Some(RateWindow {
            used_percent,
            resets_at,
        }),
        seven_day: None,
    }
}

fn percent(snapshot: &Snapshot) -> Option<f64> {
    snapshot
        .five_hour
        .as_ref()
        .map(|window| window.used_percent)
}

/// Which reading wins, which window has expired and when the change is announced, over one run.
#[test]
fn the_newest_reading_wins_and_changes_are_announced_once_per_interval() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("agent-usage.json");
    let bed = bed(&path);
    let later = SystemClock.now().timestamp().as_second() + 3600;
    let passed = later - 7200;
    // what is reported, seconds slept before it, the percent shown after, notices so far
    let steps: [(&str, RateLimits, u64, Option<f64>, usize); 7] = [
        ("first", five(10.0, later), 0, Some(10.0), 1),
        ("equal reset, lower", five(5.0, later), 10, Some(10.0), 1),
        ("equal reset, higher", five(20.0, later), 0, Some(20.0), 2),
        ("inside the interval", five(30.0, later), 9, Some(30.0), 2),
        ("earlier reset", five(90.0, later - 1), 1, Some(30.0), 2),
        (
            "later reset, lower, over the cap",
            five(150.0, later + 1),
            0,
            Some(100.0),
            3,
        ),
        (
            "expired week",
            RateLimits {
                five_hour: None,
                seven_day: Some(RateWindow {
                    used_percent: 1.0,
                    resets_at: passed,
                }),
            },
            10,
            Some(100.0),
            4,
        ),
    ];
    assert_eq!(bed.usage.get().state, STATE_WAITING);
    for (name, limits, sleep, want, notices) in steps {
        bed.clock.advance(Duration::from_secs(sleep));
        bed.usage.usage("t", limits);
        let got = bed.usage.get();
        assert_eq!(percent(&got), want, "{name}");
        assert_eq!(got.seven_day, None, "{name}");
        assert_eq!(bed.noticed.load(Ordering::SeqCst), notices, "{name}");
    }

    let mode = fs::metadata(&path).expect("kept").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(reload(&path).get(), bed.usage.get());

    bed.on.store(false, Ordering::SeqCst);
    bed.usage.usage("t", five(40.0, later + 2));
    assert_eq!(bed.usage.get().state, STATE_OFF);
    bed.on.store(true, Ordering::SeqCst);
    assert_eq!(percent(&bed.usage.get()), Some(100.0));

    fs::write(&path, "not json").expect("write");
    assert_eq!(reload(&path).get().state, STATE_WAITING);
}
