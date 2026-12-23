//! The operations log: recent ops newest first, two lanes (foreground, background), filters, and
//! the snapshot-then-events join that keeps a finished op from showing as running.

use gpui::{App, Context, Subscription};
use jiff::Timestamp;
use kira_query::client;
use kira_query::hub;
use kira_wire::bridge::{OPS_SERVICE_CANCEL, OPS_SERVICE_RECENT, OpsCancelArgs, OpsRecentArgs};
use kira_wire::channels::{OP_BATCH, OP_UPDATE};
use kira_wire::oplog::Record;

use crate::log;

pub const MAX_RECORDS: usize = 500;
pub const MAX_BACKGROUND: usize = 300;
pub const HYDRATE_LIMIT: i64 = 200;
/// Same key as the web's persisted toggle.
pub const SHOW_BACKGROUND_KEY: &str = "kira.ops.showBackground";
/// Facet of a database op: `database:<connection id>`.
pub const DB_FACET_PREFIX: &str = "database:";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusFilter {
    #[default]
    All,
    Running,
    Error,
}

/// Whether `record` passes the status filter and the trimmed, case-insensitive text. `extra` is
/// searchable text beyond command, kind and error.
pub fn matches(record: &Record, filter_text: &str, status: StatusFilter, extra: &str) -> bool {
    match status {
        StatusFilter::Running if record.status != "running" => return false,
        StatusFilter::Error if record.status != "error" => return false,
        _ => {}
    }
    let text = filter_text.trim().to_lowercase();
    if text.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {} {}",
        record.command.as_deref().unwrap_or_default(),
        record.kind,
        record.error.as_deref().unwrap_or_default(),
        extra
    )
    .to_lowercase();
    haystack.contains(&text)
}

/// The facet the ops panel filters by: a database op by connection, any other by module.
pub fn facet_of(record: &Record) -> String {
    if record.module == "database" {
        format!(
            "{DB_FACET_PREFIX}{}",
            record.connection_id.as_deref().unwrap_or_default()
        )
    } else {
        record.module.clone()
    }
}

/// Text the ops panel's filter also searches. `connection_name` comes from the connections list.
pub fn search_text(record: &Record, connection_name: &str) -> String {
    format!(
        "{} {} {} {} {}",
        record.repo_name, record.source, record.module, record.subject, connection_name
    )
}

/// Replaces the record with the same id, else puts it first and trims its lane.
fn apply_update(records: &mut Vec<Record>, record: Record) {
    if let Some(at) = records.iter().position(|r| r.id == record.id) {
        records[at] = record;
        return;
    }
    let background = record.background;
    records.insert(0, record);
    let cap = if background {
        MAX_BACKGROUND
    } else {
        MAX_RECORDS
    };
    let mut count = 0;
    let over = records.iter().position(|r| {
        if r.background != background {
            return false;
        }
        count += 1;
        count > cap
    });
    if let Some(at) = over {
        records.remove(at);
    }
}

#[derive(Default)]
pub struct OpLog {
    /// Newest first.
    pub records: Vec<Record>,
    pub filter_text: String,
    pub status_filter: StatusFilter,
    /// Selected facets; empty means all.
    pub facet_values: Vec<String>,
    pub hydrated: bool,
    /// Epoch milliseconds of the last Clear; rows of other stores older than it stay hidden.
    pub cleared_at: i64,
    pub show_background: bool,
    /// Updates that came before the snapshot, in arrival order; `None` once the log is live.
    buffered: Option<Vec<Record>>,
    subscriptions: Vec<Subscription>,
}

impl OpLog {
    /// Starts buffering events. Call before asking for the snapshot.
    pub fn begin_hydrate(&mut self) {
        self.buffered = Some(Vec::new());
    }

    /// One pushed record: buffered until the snapshot lands, applied after.
    pub fn receive(&mut self, record: Record) {
        match &mut self.buffered {
            // A later state of one op keeps the op's first place.
            Some(buffer) => match buffer.iter_mut().find(|r| r.id == record.id) {
                Some(slot) => *slot = record,
                None => buffer.push(record),
            },
            None => apply_update(&mut self.records, record),
        }
    }

    /// Joins the snapshot with what was buffered. A failed snapshot (`None`) keeps what is shown
    /// and still goes live, or the buffer would grow and no update would apply.
    pub fn finish_hydrate(&mut self, snapshot: Option<Vec<Record>>) {
        let mut records = match snapshot {
            Some(mut records) => {
                records.retain(|record| !self.cleared(record));
                records
            }
            None => std::mem::take(&mut self.records),
        };
        for record in self.buffered.take().unwrap_or_default() {
            apply_update(&mut records, record);
        }
        self.records = records;
        self.hydrated = true;
    }

    /// Whether `record` started before the last Clear.
    fn cleared(&self, record: &Record) -> bool {
        record
            .started_at
            .parse::<Timestamp>()
            .is_ok_and(|at| at.as_millisecond() < self.cleared_at)
    }

    pub fn clear(&mut self, now_ms: i64) {
        self.records.clear();
        self.cleared_at = now_ms;
    }

    pub fn reset_filters(&mut self) {
        self.filter_text.clear();
        self.status_filter = StatusFilter::All;
        self.facet_values.clear();
    }

    pub fn facet_allows(&self, value: &str) -> bool {
        self.facet_values.is_empty() || self.facet_values.iter().any(|v| v == value)
    }

    /// Records the panel lists. `extra` gives the record's additional search text.
    pub fn visible<'a>(&'a self, extra: impl Fn(&Record) -> String + 'a) -> Vec<&'a Record> {
        self.records
            .iter()
            .filter(|record| {
                if record.background && !self.show_background {
                    return false;
                }
                self.facet_allows(&facet_of(record))
                    && matches(
                        record,
                        &self.filter_text,
                        self.status_filter,
                        &extra(record),
                    )
            })
            .collect()
    }

    pub fn running_count(&self) -> usize {
        self.records
            .iter()
            .filter(|r| r.status == "running" && !r.background)
            .count()
    }

    pub fn background_count(&self) -> usize {
        self.records.iter().filter(|r| r.background).count()
    }

    /// Follows the op channels and loads the recent ops. The subscriptions come first, so an op
    /// that finishes during the call is not lost.
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        self.subscriptions.clear();
        let weak = cx.entity().downgrade();
        let update = hub::subscribe(OP_UPDATE, cx, {
            let weak = weak.clone();
            move |push, cx| {
                if let Ok(record) = push.payload {
                    weak.update(cx, |log, cx| {
                        log.receive(record);
                        cx.notify();
                    })
                    .ok();
                }
            }
        });
        let batch = hub::subscribe(OP_BATCH, cx, {
            let weak = weak.clone();
            move |push, cx| {
                if let Ok(records) = push.payload {
                    weak.update(cx, |log, cx| {
                        for record in records {
                            log.receive(record);
                        }
                        cx.notify();
                    })
                    .ok();
                }
            }
        });
        // Dropped events can hide a finish: read the recent ops again.
        let resync = hub::on_resync(cx, move |cx| {
            weak.update(cx, |log, cx| log.load(cx)).ok();
        });
        self.subscriptions = vec![update, batch, resync];
        self.load(cx);
    }

    /// Reads the recent ops, buffering what arrives meanwhile.
    fn load(&mut self, cx: &mut Context<Self>) {
        self.begin_hydrate();
        let call = client::call(
            OPS_SERVICE_RECENT,
            (OpsRecentArgs {
                limit: HYDRATE_LIMIT,
            },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let snapshot = match call.wait().await {
                Ok(records) => Some(records),
                Err(error) => {
                    log::warn("opLog", "cannot load recent ops", Some(&error));
                    None
                }
            };
            this.update(cx, |log, cx| {
                log.finish_hydrate(snapshot);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Asks the backend to cancel one op; a failure is logged only.
pub fn cancel(op_id: &str, cx: &App) {
    let call = client::call(
        OPS_SERVICE_CANCEL,
        (OpsCancelArgs {
            op_id: op_id.to_owned(),
        },),
        cx,
    );
    cx.spawn(async move |_| {
        if let Err(error) = call.wait().await {
            log::warn("opLog", "cancel failed", Some(&error));
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(id: &str, status: &str, background: bool) -> Record {
        Record {
            id: id.into(),
            status: status.into(),
            background,
            ..Record::default()
        }
    }

    #[test]
    fn a_resync_keeps_order_old_rows_and_the_last_clear() {
        let started = |id: &str, at: &str| Record {
            started_at: at.into(),
            ..op(id, "ok", false)
        };
        let ids = |log: &OpLog| log.records.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        let mut log = OpLog::default();
        log.begin_hydrate();
        log.receive(op("z", "ok", false));
        log.receive(op("a", "ok", false));
        log.finish_hydrate(Some(Vec::new()));
        assert_eq!(ids(&log), ["a", "z"], "arrival order, newest first");

        log.begin_hydrate();
        log.finish_hydrate(None);
        assert_eq!(ids(&log), ["a", "z"], "a failed read wipes nothing");

        log.clear(2_000);
        log.begin_hydrate();
        log.finish_hydrate(Some(vec![
            started("new", "1970-01-01T00:00:03Z"),
            started("old", "1970-01-01T00:00:01Z"),
        ]));
        assert_eq!(ids(&log), ["new"], "cleared rows stay cleared");
    }

    #[test]
    fn an_update_during_the_snapshot_wins_over_it() {
        let mut log = OpLog::default();
        log.begin_hydrate();
        log.receive(op("a", "ok", false));
        log.receive(op("b", "running", false));
        log.finish_hydrate(Some(vec![op("a", "running", false)]));
        assert_eq!(log.records.len(), 2);
        let a = log
            .records
            .iter()
            .find(|r| r.id == "a")
            .map(|r| r.status.as_str());
        assert_eq!(a, Some("ok"));
        assert!(log.hydrated);
        log.receive(op("c", "running", false));
        assert_eq!(log.records[0].id, "c");
    }

    #[test]
    fn each_lane_trims_on_its_own() {
        let mut records = Vec::new();
        for i in 0..MAX_BACKGROUND {
            apply_update(&mut records, op(&format!("bg{i}"), "ok", true));
        }
        for i in 0..MAX_RECORDS {
            apply_update(&mut records, op(&format!("fg{i}"), "ok", false));
        }
        assert_eq!(records.len(), MAX_BACKGROUND + MAX_RECORDS);
        apply_update(&mut records, op("fg-new", "ok", false));
        assert_eq!(records.len(), MAX_BACKGROUND + MAX_RECORDS);
        assert!(records.iter().all(|r| r.id != "fg0"));
        assert!(records.iter().any(|r| r.id == "bg0"));
        apply_update(&mut records, op("bg-new", "ok", true));
        assert!(records.iter().all(|r| r.id != "bg0"));
    }

    #[test]
    fn background_rows_hide_until_shown() {
        let mut log = OpLog {
            records: vec![op("a", "running", true), op("b", "error", false)],
            ..OpLog::default()
        };
        assert_eq!(log.visible(|_| String::new()).len(), 1);
        log.show_background = true;
        assert_eq!(log.visible(|_| String::new()).len(), 2);
        log.status_filter = StatusFilter::Error;
        assert_eq!(log.visible(|_| String::new()).len(), 1);
    }

    #[gpui::test]
    fn lost_events_mean_a_fresh_read_of_the_recent_ops(cx: &mut gpui::TestAppContext) {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        use gpui::AppContext as _;
        use kira_backend::fake::Fake;
        use kira_wire::Channel;

        let fake = Fake::new();
        let reads = Arc::new(AtomicUsize::new(0));
        let counted = reads.clone();
        fake.on(OPS_SERVICE_RECENT, move |_: (OpsRecentArgs,)| {
            // The first read sees the op running; the one after the loss sees it finished.
            let status = if counted.fetch_add(1, Ordering::SeqCst) == 0 {
                "running"
            } else {
                "ok"
            };
            Ok(vec![op("a", status, false)])
        });
        let log = cx.update(|cx| {
            crate::testing::install_backend(&fake, cx);
            cx.new(|cx| {
                let mut log = OpLog::default();
                log.follow(cx);
                log
            })
        });
        cx.run_until_parked();
        assert_eq!(
            log.read_with(cx, |l, _| l.records[0].status.clone()),
            "running"
        );
        let noise: Channel<u8> = Channel::new("test:noise");
        for _ in 0..5_000 {
            assert!(fake.publish(noise, &1).is_ok());
        }
        cx.run_until_parked();
        assert_eq!(log.read_with(cx, |l, _| l.records[0].status.clone()), "ok");
    }
}
