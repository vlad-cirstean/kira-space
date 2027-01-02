//! Fires scheduled scripts while the program is open. A missed due time is reported, never caught
//! up. One future holds the whole state and drives the starts itself, so a slow one holds back no
//! other script.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::{self, BoxFuture, FutureExt};
use futures_util::stream::{FuturesUnordered, StreamExt};
use jiff::ZonedDateTime;
use kira_svc_scripts::cron;
use kira_wire::scripts::Schedule;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::seams::{Fire, Missed, Scripts, WallTimer};

/// How late a due time may be served before it counts as missed, as after sleep or a clock jump.
pub const DEFAULT_LATE: Duration = Duration::from_secs(60);
/// The longest one wait: a timer can stall while the machine sleeps, so the wall clock is read
/// again this often.
pub const MAX_WAIT: Duration = Duration::from_secs(30);

pub(crate) const TURNED_OFF: &str = "the schedule was turned off";
pub(crate) const REMOVED: &str = "the script was removed";

struct Entry {
    next: ZonedDateTime,
    cron: String,
    zone: String,
}

/// A call on [`Fire`]; it yields the script that is no longer busy, if one.
type Call = BoxFuture<'static, Option<String>>;

#[derive(Default)]
struct State {
    entries: BTreeMap<String, Entry>,
    /// The scripts whose start has not returned.
    busy: HashSet<String>,
    calls: FuturesUnordered<Call>,
}

pub struct Scheduler {
    scripts: Arc<dyn Scripts>,
    fire: Arc<dyn Fire>,
    timer: Arc<dyn WallTimer>,
    late: Duration,
    changed: Notify,
}

impl Scheduler {
    pub fn new(scripts: Arc<dyn Scripts>, fire: Arc<dyn Fire>, timer: Arc<dyn WallTimer>) -> Self {
        Self {
            scripts,
            fire,
            timer,
            late: DEFAULT_LATE,
            changed: Notify::new(),
        }
    }

    #[must_use]
    pub fn with_late(mut self, late: Duration) -> Self {
        self.late = late;
        self
    }

    /// Reads the schedules again; calls made before the loop looks count once.
    pub fn reload(&self) {
        self.changed.notify_one();
    }

    /// Runs until `stop`, then waits for the starts still going. Call once.
    pub async fn run(&self, stop: CancellationToken) {
        let mut state = State::default();
        self.sync(&mut state);
        while !stop.is_cancelled() {
            let earliest = state.entries.values().map(|entry| &entry.next).min();
            let now = self.timer.now();
            let wait = match earliest {
                Some(due) if due.timestamp() <= now.timestamp() => {
                    self.tick(&mut state, &now);
                    continue;
                }
                Some(due) => {
                    let left = due.timestamp().duration_since(now.timestamp());
                    self.timer.after(left.unsigned_abs().min(MAX_WAIT))
                }
                None => future::pending().boxed(),
            };
            tokio::select! {
                biased;
                () = stop.cancelled() => break,
                () = self.changed.notified() => self.sync(&mut state),
                Some(done) = state.calls.next() => {
                    if let Some(script_id) = done {
                        state.busy.remove(&script_id);
                    }
                }
                () = wait => self.tick(&mut state, &self.timer.now()),
            }
        }
        while state.calls.next().await.is_some() {}
    }

    /// Matches the entries to the saved schedules. A changed pattern or zone re-arms from now; a
    /// removed or turned off one is retired.
    fn sync(&self, state: &mut State) {
        let list = match self.scripts.list() {
            Ok(list) => list,
            Err(error) => {
                tracing::warn!(scope = "scriptruns", err = %error, "scheduler: list scripts");
                return;
            }
        };
        let known: BTreeMap<String, Option<Schedule>> = list
            .into_iter()
            .map(|script| (script.id, script.schedule))
            .collect();
        let State { entries, calls, .. } = state;
        let gone: Vec<(String, &'static str)> = entries
            .keys()
            .filter_map(|id| match known.get(id) {
                Some(Some(schedule)) if schedule.enabled => None,
                Some(_) => Some((id.clone(), TURNED_OFF)),
                None => Some((id.clone(), REMOVED)),
            })
            .collect();
        for (id, reason) in gone {
            entries.remove(&id);
            calls.push(self.retire(id, reason));
        }
        let now = self.timer.now();
        for (id, schedule) in known {
            let Some(schedule) = schedule.filter(|schedule| schedule.enabled) else {
                continue;
            };
            let same = entries
                .get(&id)
                .is_some_and(|old| old.cron == schedule.cron && old.zone == schedule.timezone);
            if same {
                continue;
            }
            match next_after(&schedule.cron, &schedule.timezone, &now) {
                Some(next) => {
                    let entry = Entry {
                        next,
                        cron: schedule.cron,
                        zone: schedule.timezone,
                    };
                    entries.insert(id, entry);
                }
                None => {
                    entries.remove(&id);
                }
            }
        }
    }

    /// Serves every due entry in order of its due time, then moves each to its next one.
    fn tick(&self, state: &mut State, now: &ZonedDateTime) {
        let mut due: Vec<(ZonedDateTime, String)> = state
            .entries
            .iter()
            .filter(|(_, entry)| entry.next.timestamp() <= now.timestamp())
            .map(|(id, entry)| (entry.next.clone(), id.clone()))
            .collect();
        due.sort_by_key(|(at, _)| at.timestamp());
        for (at, id) in due {
            advance(&mut state.entries, &id, now);
            let behind = now.timestamp().duration_since(at.timestamp());
            let call = if behind.unsigned_abs() > self.late {
                self.miss(id, at, Missed::Late)
            } else if state.busy.insert(id.clone()) {
                self.start(id, at)
            } else {
                self.miss(id, at, Missed::StartBusy)
            };
            state.calls.push(call);
        }
    }

    fn start(&self, id: String, due: ZonedDateTime) -> Call {
        let fire = Arc::clone(&self.fire);
        async move {
            fire.fire(&id, due).await;
            Some(id)
        }
        .boxed()
    }

    fn miss(&self, id: String, due: ZonedDateTime, why: Missed) -> Call {
        let fire = Arc::clone(&self.fire);
        async move {
            fire.miss(&id, due, why).await;
            None
        }
        .boxed()
    }

    fn retire(&self, id: String, reason: &'static str) -> Call {
        let fire = Arc::clone(&self.fire);
        async move {
            fire.retire(&id, reason).await;
            None
        }
        .boxed()
    }
}

/// A pattern or zone that no longer reads gives none.
fn next_after(pattern: &str, zone: &str, after: &ZonedDateTime) -> Option<ZonedDateTime> {
    cron::next(pattern, zone, after, 1).ok()?.into_iter().next()
}

/// Moves an entry past its due time: to the next one, or from `now` when that has passed too.
fn advance(entries: &mut BTreeMap<String, Entry>, id: &str, now: &ZonedDateTime) {
    let Some(entry) = entries.get_mut(id) else {
        return;
    };
    let next = next_after(&entry.cron, &entry.zone, &entry.next)
        .filter(|next| next.timestamp() > now.timestamp())
        .or_else(|| next_after(&entry.cron, &entry.zone, now));
    match next {
        Some(next) => entry.next = next,
        None => {
            entries.remove(id);
        }
    }
}
