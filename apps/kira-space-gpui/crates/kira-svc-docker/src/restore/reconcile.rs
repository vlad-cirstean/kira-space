//! Folds one observation into the previous snapshot.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use kira_wire::docker::{RestoreItem, RestoreState};

use super::{Entry, Observation, Observed, Snapshot, TOUCH_EVERY, Timing, Tracking};

fn ms(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

fn by_id(o: &Observation) -> HashMap<&str, &Observed> {
    o.containers.iter().map(|c| (c.id.as_str(), c)).collect()
}

pub(super) fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
}

fn entry_of(c: &Observed, now: i64) -> Entry {
    Entry {
        id: c.id.clone(),
        name: c.name.clone(),
        image: c.image.clone(),
        compose_project: c.project.clone(),
        compose_service: c.service.clone(),
        depends_on: c.depends_on.clone(),
        restart_policy: c.policy.clone(),
        added_at: now,
        stopped_seen_at: 0,
    }
}

fn tracked(c: &Observed) -> bool {
    c.running && !c.excluded && !c.auto_remove
}

/// A fresh snapshot of what runs now.
pub fn rebuild_tracking(o: &Observation, now: i64) -> Snapshot {
    let mut entries: Vec<Entry> = o
        .containers
        .iter()
        .filter(|c| tracked(c))
        .map(|c| entry_of(c, now))
        .collect();
    sort_entries(&mut entries);
    Snapshot {
        engine_id: o.engine_id.clone(),
        context: o.context.clone(),
        host: o.host.clone(),
        boot_id: o.boot_id.clone(),
        boot_at: o.boot_at,
        state: Tracking::Tracking,
        detected_at: 0,
        updated_at: now,
        entries,
    }
}

/// Where each entry stands, by compose project and name.
pub fn item_statuses(s: &Snapshot, o: &Observation, now: i64, t: Timing) -> Vec<RestoreItem> {
    let ids = by_id(o);
    let running_names: HashSet<&str> = o
        .containers
        .iter()
        .filter(|c| c.running)
        .map(|c| c.name.as_str())
        .collect();
    let mut items: Vec<RestoreItem> = s
        .entries
        .iter()
        .map(|e| {
            let policy = matches!(e.restart_policy.as_str(), "always" | "unless-stopped");
            let status = match ids.get(e.id.as_str()) {
                Some(c) if c.running => "back",
                None if running_names.contains(e.name.as_str()) => "back",
                None => "gone",
                Some(_) if policy && now - s.boot_at < ms(t.policy_wait) => "waiting",
                Some(_) => "restorable",
            };
            RestoreItem {
                id: e.id.clone(),
                name: e.name.clone(),
                image: e.image.clone(),
                compose_project: e.compose_project.clone(),
                compose_service: e.compose_service.clone(),
                status: status.to_owned(),
                error: String::new(),
            }
        })
        .collect();
    items.sort_by(|a, b| (&a.compose_project, &a.name).cmp(&(&b.compose_project, &b.name)));
    items
}

fn has_open(items: &[RestoreItem]) -> bool {
    items
        .iter()
        .any(|item| matches!(item.status.as_str(), "restorable" | "waiting"))
}

/// The wire's view: a pending snapshot lists its items, anything else is `none`.
pub fn build_state(s: Option<&Snapshot>, o: &Observation, now: i64, t: Timing) -> RestoreState {
    let mut state = RestoreState {
        state: "none".to_owned(),
        engine_id: o.engine_id.clone(),
        context: o.context.clone(),
        ..RestoreState::default()
    };
    if let Some(s) = s
        && s.state == Tracking::Pending
    {
        "pending".clone_into(&mut state.state);
        state.detected_at = s.detected_at;
        state.boot_at = s.boot_at;
        state.items = item_statuses(s, o, now, t);
    }
    state
}

/// The new snapshot, and whether it differs from `previous` enough to save.
pub fn reconcile(
    previous: Option<&Snapshot>,
    o: &Observation,
    now: i64,
    t: Timing,
) -> (Snapshot, bool) {
    let Some(previous) = previous else {
        return (rebuild_tracking(o, now), true);
    };
    let mut s = previous.clone();
    s.context.clone_from(&o.context);
    s.host.clone_from(&o.host);
    if s.state == Tracking::Pending {
        return reconcile_pending(s, o, now, t);
    }
    if let Some(pending) = detect_restart(&s, o, now, t) {
        return (pending, true);
    }
    let mut changed = follow_boot(&mut s, o);
    changed |= update_entries(&mut s, o, now, t);
    touch(s, changed, now)
}

fn follow_boot(s: &mut Snapshot, o: &Observation) -> bool {
    if o.boot_id.is_empty() || o.boot_id == s.boot_id {
        return false;
    }
    s.boot_id.clone_from(&o.boot_id);
    s.boot_at = o.boot_at;
    true
}

fn touch(mut s: Snapshot, mut changed: bool, now: i64) -> (Snapshot, bool) {
    if changed || now - s.updated_at >= TOUCH_EVERY {
        s.updated_at = now;
        changed = true;
    }
    (s, changed)
}

/// A pending snapshot stays frozen: it follows a further restart and clears once nothing is open.
fn reconcile_pending(mut s: Snapshot, o: &Observation, now: i64, t: Timing) -> (Snapshot, bool) {
    let changed = follow_boot(&mut s, o);
    if !has_open(&item_statuses(&s, o, now, t)) {
        return (rebuild_tracking(o, now), true);
    }
    touch(s, changed, now)
}

/// The pending snapshot, when the boot marker moved (or, without a bridge, an outage was seen) and
/// something is left to restore.
fn detect_restart(s: &Snapshot, o: &Observation, now: i64, t: Timing) -> Option<Snapshot> {
    let both = !s.boot_id.is_empty() && !o.boot_id.is_empty();
    let boot_changed = both && s.boot_id != o.boot_id;
    let outage = s.boot_id.is_empty() && o.boot_id.is_empty() && o.unreachable_since > 0;
    if !boot_changed && !outage {
        return None;
    }
    let mut pending = s.clone();
    if boot_changed {
        pending.boot_id.clone_from(&o.boot_id);
        pending.boot_at = o.boot_at;
    } else {
        pending.boot_at = now;
        // Only what the outage can explain: running, missing, or stopped no earlier than it.
        let ids = by_id(o);
        let floor = o.unreachable_since - ms(t.grace);
        pending.entries.retain(|e| {
            ids.get(e.id.as_str())
                .is_none_or(|c| c.running || c.finished_at >= floor)
        });
    }
    if !has_open(&item_statuses(&pending, o, now, t)) {
        return None;
    }
    pending.state = Tracking::Pending;
    pending.detected_at = now;
    pending.updated_at = now;
    Some(pending)
}

/// The steady pass: refresh running entries, drop those stopped past the grace, add new ones.
fn update_entries(s: &mut Snapshot, o: &Observation, now: i64, t: Timing) -> bool {
    let mut changed = false;
    let ids = by_id(o);
    let known: HashSet<String> = s.entries.iter().map(|e| e.id.clone()).collect();
    s.entries.retain_mut(|e| {
        match ids.get(e.id.as_str()) {
            Some(c) if c.running => {
                if e.stopped_seen_at != 0 {
                    e.stopped_seen_at = 0;
                    changed = true;
                }
                if e.name != c.name {
                    e.name.clone_from(&c.name);
                    changed = true;
                }
            }
            _ if e.stopped_seen_at == 0 => {
                e.stopped_seen_at = now;
                changed = true;
            }
            _ if now - e.stopped_seen_at >= ms(t.grace) => {
                changed = true;
                return false;
            }
            _ => {}
        }
        true
    });
    for c in &o.containers {
        if !known.contains(&c.id) && tracked(c) {
            s.entries.push(entry_of(c, now));
            changed = true;
        }
    }
    if changed {
        sort_entries(&mut s.entries);
    }
    changed
}
