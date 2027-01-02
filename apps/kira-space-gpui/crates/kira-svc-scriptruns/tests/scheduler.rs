#![cfg(test)]

#[path = "support/clock.rs"]
mod clock;
#[path = "support/fire.rs"]
mod fire;
#[path = "support/scripts.rs"]
mod scripts;
#[path = "support/stall_clock.rs"]
mod stall_clock;

use std::sync::{Arc, Mutex, PoisonError};

use futures_util::future::BoxFuture;
use jiff::ZonedDateTime;
use kira_svc_scriptruns::scheduler::{MAX_WAIT, Scheduler};
use kira_svc_scriptruns::seams::{Fire, Missed, WallTimer};
use kira_wire::scripts::{CustomScript, Schedule};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use clock::FakeClock;
use fire::{Fired, RecordFire};
use scripts::MemScripts;
use stall_clock::StallClock;

fn at(hour: i8, minute: i8, second: i8) -> ZonedDateTime {
    let text = format!("2026-06-01T{hour:02}:{minute:02}:{second:02}[UTC]");
    match text.parse() {
        Ok(at) => at,
        Err(error) => panic!("{text}: {error}"),
    }
}

fn scheduled(id: &str, cron: &str, enabled: bool) -> CustomScript {
    CustomScript {
        id: id.to_owned(),
        schedule: Some(Schedule {
            cron: cron.to_owned(),
            timezone: "UTC".to_owned(),
            enabled,
            ..Schedule::default()
        }),
        ..CustomScript::default()
    }
}

fn saved(list: Vec<CustomScript>) -> Arc<MemScripts> {
    Arc::new(MemScripts(Mutex::new(list)))
}

fn replace(scripts: &MemScripts, list: Vec<CustomScript>) {
    *scripts.0.lock().unwrap_or_else(PoisonError::into_inner) = list;
}

fn fired(record: &RecordFire) -> Vec<Fired> {
    record
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Lets the scheduler, which shares the test's task, run until it waits again.
async fn settle() {
    for _ in 0..32 {
        tokio::task::yield_now().await;
    }
}

/// Runs the scheduler beside `steps`, then stops it and waits for it to end.
async fn drive(scheduler: &Scheduler, steps: impl Future<Output = ()>) {
    let stop = CancellationToken::new();
    let stopper = async {
        settle().await;
        steps.await;
        stop.cancel();
    };
    tokio::join!(scheduler.run(stop.clone()), stopper);
}

#[tokio::test]
async fn fires_at_exact_instants() {
    let clock = Arc::new(FakeClock::at(at(8, 0, 0)));
    let record = Arc::new(RecordFire::default());
    let scripts = saved(vec![scheduled("a", "*/15 * * * *", true)]);
    let scheduler = Scheduler::new(scripts, record.clone(), clock.clone());
    drive(&scheduler, async {
        for due in [at(8, 15, 0), at(8, 30, 0), at(8, 45, 0), at(9, 0, 0)] {
            clock.set(due);
            settle().await;
        }
    })
    .await;
    let want: Vec<Fired> = [at(8, 15, 0), at(8, 30, 0), at(8, 45, 0), at(9, 0, 0)]
        .into_iter()
        .map(|due| Fired::Fire("a".to_owned(), due))
        .collect();
    assert_eq!(fired(&record), want);
}

#[tokio::test]
async fn misses_a_late_time_and_rearms_on_reload() {
    let clock = Arc::new(FakeClock::at(at(8, 0, 0)));
    let record = Arc::new(RecordFire::default());
    let scripts = saved(vec![scheduled("a", "*/15 * * * *", true)]);
    let scheduler = Scheduler::new(scripts.clone(), record.clone(), clock.clone());
    drive(&scheduler, async {
        clock.set(at(8, 16, 1));
        settle().await;
        clock.set(at(8, 30, 0));
        settle().await;
        replace(&scripts, vec![scheduled("a", "0 12 * * *", true)]);
        scheduler.reload();
        settle().await;
        clock.set(at(8, 45, 0));
        settle().await;
    })
    .await;
    let want = [
        Fired::Miss("a".to_owned(), at(8, 15, 0), Missed::Late),
        Fired::Fire("a".to_owned(), at(8, 30, 0)),
    ];
    assert_eq!(fired(&record), want);
}

#[tokio::test]
async fn disabled_never_fires_and_is_retired() {
    let clock = Arc::new(FakeClock::at(at(8, 0, 0)));
    let record = Arc::new(RecordFire::default());
    let scripts = saved(vec![
        scheduled("on", "* * * * *", true),
        scheduled("off", "* * * * *", false),
    ]);
    let scheduler = Scheduler::new(scripts.clone(), record.clone(), clock.clone());
    drive(&scheduler, async {
        clock.set(at(8, 1, 0));
        settle().await;
        replace(&scripts, vec![scheduled("on", "* * * * *", false)]);
        scheduler.reload();
        settle().await;
        replace(&scripts, vec![scheduled("on", "* * * * *", true)]);
        scheduler.reload();
        settle().await;
        replace(&scripts, Vec::new());
        scheduler.reload();
        settle().await;
    })
    .await;
    let want = [
        Fired::Fire("on".to_owned(), at(8, 1, 0)),
        Fired::Retire("on".to_owned(), "the schedule was turned off".to_owned()),
        Fired::Retire("on".to_owned(), "the script was removed".to_owned()),
    ];
    assert_eq!(fired(&record), want);
}

#[tokio::test]
async fn closes_while_a_time_is_pending() {
    let clock = Arc::new(FakeClock::at(at(8, 0, 0)));
    let record = Arc::new(RecordFire::default());
    let scripts = saved(vec![scheduled("a", "0 9 * * *", true)]);
    let scheduler = Scheduler::new(scripts, record.clone(), clock);
    drive(&scheduler, async {}).await;
    assert!(fired(&record).is_empty());
}

#[tokio::test]
async fn survives_a_stalled_timer() {
    let clock = Arc::new(StallClock::at(at(8, 0, 0)));
    let record = Arc::new(RecordFire::default());
    let scripts = saved(vec![scheduled("a", "0 * * * *", true)]);
    let scheduler = Scheduler::new(scripts, record.clone(), clock.clone());
    drive(&scheduler, async {
        // Asleep from 08:10 to 09:50: 09:00 is far too late, 10:00 is served.
        clock.wake(at(9, 50, 0));
        settle().await;
        clock.wake(at(10, 0, 0));
        settle().await;
    })
    .await;
    assert_eq!(clock.waits().first(), Some(&MAX_WAIT));
    let want = [
        Fired::Miss("a".to_owned(), at(9, 0, 0), Missed::Late),
        Fired::Fire("a".to_owned(), at(10, 0, 0)),
    ];
    assert_eq!(fired(&record), want);
}

/// Holds each start of the script `slow` until a permit is given.
struct Slow {
    record: RecordFire,
    gate: Semaphore,
}

impl Fire for Slow {
    fn fire<'a>(&'a self, script_id: &'a str, due: ZonedDateTime) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if script_id == "slow" {
                // The gate is never closed.
                if let Ok(permit) = self.gate.acquire().await {
                    permit.forget();
                }
            }
            self.record.fire(script_id, due).await;
        })
    }

    fn miss<'a>(
        &'a self,
        script_id: &'a str,
        due: ZonedDateTime,
        why: Missed,
    ) -> BoxFuture<'a, ()> {
        self.record.miss(script_id, due, why)
    }

    fn retire<'a>(&'a self, script_id: &'a str, reason: &'a str) -> BoxFuture<'a, ()> {
        self.record.retire(script_id, reason)
    }
}

#[tokio::test]
async fn a_slow_start_holds_no_other_and_the_next_one_of_it_is_missed() {
    let clock = Arc::new(FakeClock::at(at(8, 0, 0)));
    let slow = Arc::new(Slow {
        record: RecordFire::default(),
        gate: Semaphore::new(0),
    });
    let scripts = saved(vec![
        scheduled("fast", "* * * * *", true),
        scheduled("slow", "* * * * *", true),
    ]);
    let scheduler = Scheduler::new(scripts, slow.clone(), clock.clone());
    drive(&scheduler, async {
        clock.set(at(8, 1, 0));
        settle().await;
        assert_eq!(
            fired(&slow.record),
            [Fired::Fire("fast".to_owned(), at(8, 1, 0))]
        );
        clock.set(at(8, 2, 0));
        settle().await;
        // Closing waits for the start still going.
        slow.gate.add_permits(1);
    })
    .await;
    let all = fired(&slow.record);
    let busy = Fired::Miss("slow".to_owned(), at(8, 2, 0), Missed::StartBusy);
    assert!(all.contains(&busy), "{all:?}");
    assert!(
        all.contains(&Fired::Fire("slow".to_owned(), at(8, 1, 0))),
        "{all:?}"
    );
    assert_eq!(clock.now(), at(8, 2, 0));
}
