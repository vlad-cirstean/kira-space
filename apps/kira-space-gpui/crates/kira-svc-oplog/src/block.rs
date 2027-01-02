//! Operations the Go program runs: its database operations, and the ones it opens and finishes by
//! id.

use std::collections::{HashMap, HashSet};

use kira_base::time;
use kira_service::ServiceError;
use kira_wire::door::{DbOpEnded, DbOpStarted, OpFinish, OpStart};
use kira_wire::oplog::Record;

use crate::log::{Log, Op};
use crate::record::{Meta, Origin, category, module, status, trigger};
use crate::redact::truncate_runes;
use crate::writer::Job;

/// Bounds database rows between prunes.
const PRUNE_EVERY: u32 = 500;
const MAX_COMMAND_BYTES: usize = 64 * 1024;
const MAX_ERROR_BYTES: usize = 8 * 1024;
pub(crate) const APP_EXITED: &str = "app exited";
pub(crate) const PROGRAM_STOPPED: &str = "the data program stopped";

const KINDS: &[&str] = &[
    "connect",
    "disconnect",
    "children",
    "describe",
    "definition",
    "test",
    "read",
    "count",
    "mutate",
    "execute",
    "transfer",
    "http",
    "exec",
    "grpc",
    "schemaColumns",
    "keyTypes",
    "preconnect",
    // A catalog probe older versions ran for the table list; kept so their log rows still read.
    // v0.5 minor bump: drop.
    "tables",
];

/// How long database operation rows are kept.
pub trait Retention: Send + Sync + 'static {
    fn database_days(&self) -> i64;
}

/// What `op:end` needs from `op:start`; `dup` marks a reused id, so only live updates go out.
struct InFlight {
    record: Record,
    incognito: bool,
    dup: bool,
}

#[derive(Default)]
pub(crate) struct Block {
    database: HashMap<String, InFlight>,
    /// Operations opened by `DoorOps.Start`.
    opened: HashMap<String, Op>,
    /// Database operations settled without their end, whose late end is ignored.
    settled: HashSet<String>,
    finished: u32,
}

impl Block {
    pub(crate) fn database_started(&mut self, log: &Log, event: DbOpStarted) {
        if !KINDS.contains(&event.kind.as_str()) {
            return;
        }
        let source = match event.source.as_str() {
            source @ (trigger::USER | trigger::MCP) => source,
            _ => trigger::USER,
        }
        .to_owned();
        let record = Record {
            id: event.op_id.clone(),
            started_at: event.started_at,
            category: category::DB.to_owned(),
            kind: event.kind,
            status: status::RUNNING.to_owned(),
            module: module::DB.to_owned(),
            trigger: source.clone(),
            source,
            subject: event
                .connection_id
                .as_ref()
                .map(|_| event.connection_name)
                .unwrap_or_default(),
            repeat: 1,
            cancellable: true,
            connection_id: event.connection_id,
            tab_id: event.tab_id,
            delay_ms: Some(event.delay_ms).filter(|delay| *delay > 0),
            ..Record::default()
        };
        let dup = !log.admit(record.clone(), !event.incognito);
        if dup {
            log.announce(record.clone());
        }
        self.settled.remove(&event.op_id);
        self.database.insert(
            event.op_id,
            InFlight {
                record,
                incognito: event.incognito,
                dup,
            },
        );
    }

    pub(crate) fn database_ended(
        &mut self,
        log: &Log,
        retention: &dyn Retention,
        event: DbOpEnded,
    ) {
        if !matches!(
            event.status.as_str(),
            status::OK | status::ERROR | status::CANCELLED
        ) {
            return;
        }
        if self.settled.remove(&event.op_id) {
            return;
        }
        // An end with no start shows once as a "test" operation, so no result is lost.
        let op = self
            .database
            .remove(&event.op_id)
            .unwrap_or_else(|| InFlight {
                record: Record {
                    id: event.op_id.clone(),
                    started_at: time::iso(log.clock().now().timestamp()),
                    category: category::DB.to_owned(),
                    kind: "test".to_owned(),
                    module: module::DB.to_owned(),
                    trigger: trigger::USER.to_owned(),
                    source: trigger::USER.to_owned(),
                    repeat: 1,
                    status: status::RUNNING.to_owned(),
                    ..Record::default()
                },
                incognito: false,
                dup: true,
            });
        let id = event.op_id.clone();
        let apply = |record: &mut Record| {
            record.status = event.status;
            record.duration_ms = Some(event.duration_ms);
            record.rows = event.rows;
            record.path = event.path;
            record.cancellable = false;
            record.command_truncated = event
                .command
                .as_ref()
                .is_some_and(|command| command.len() > MAX_COMMAND_BYTES);
            record.command = event
                .command
                .map(|command| truncate_runes(&command, MAX_COMMAND_BYTES));
            record.error = event
                .error
                .map(|error| truncate_runes(&error, MAX_ERROR_BYTES));
        };
        if op.dup {
            let mut record = op.record;
            apply(&mut record);
            log.announce(record);
            return;
        }
        if log.settle(&id, apply) && !op.incognito {
            self.finished += 1;
            if self.finished >= PRUNE_EVERY {
                self.finished = 0;
                let job = Job::PruneDb(retention.database_days());
                log.queue().submit(job, log.clock());
            }
        }
    }

    /// Finishes, as failed with `why`, the operations that never ended.
    pub(crate) fn settle_all(&mut self, log: &Log, why: &str) {
        for (_, op) in self.opened.drain() {
            op.finish(status::ERROR, why);
        }
        let now = log.clock().now().timestamp().as_millisecond();
        // Only the last loss that left something can still see a late end.
        if !self.database.is_empty() {
            self.settled.clear();
        }
        for (id, op) in self.database.drain() {
            self.settled.insert(id.clone());
            if op.dup {
                continue;
            }
            let elapsed = time::iso_to_ms(&op.record.started_at)
                .map_or(0, |started| now.saturating_sub(started).max(0));
            log.settle(&id, |record| {
                record.status = status::ERROR.to_owned();
                record.duration_ms = Some(elapsed);
                record.error = Some(why.to_owned());
                record.cancellable = false;
            });
        }
    }

    /// `DoorOps.Start`: an exec run of the Go program, which registered its cancel before the
    /// call. `cancel` asks for it.
    pub(crate) fn opened(
        &mut self,
        log: &Log,
        start: OpStart,
        cancel: impl FnMut() -> bool + Send + 'static,
    ) -> Result<(), ServiceError> {
        if start.id.is_empty() {
            return Err(ServiceError::required("id"));
        }
        if self.opened.contains_key(&start.id) {
            return Ok(());
        }
        let source = if start.source.is_empty() {
            "MCP exec".to_owned()
        } else {
            start.source
        };
        let origin = Origin {
            module: module::EXEC.to_owned(),
            trigger: trigger::MCP.to_owned(),
            label: source.clone(),
            task_id: start.task_id,
            background: false,
        };
        let meta = Meta {
            category: category::EXEC.to_owned(),
            kind: start.kind,
            subject: start.target,
            source,
            ..Meta::default()
        };
        let op = log.start_with_id(start.id.clone(), &origin, None, meta);
        op.set_command(&start.command);
        op.set_cancel(cancel);
        self.opened.insert(start.id, op);
        Ok(())
    }

    /// `DoorOps.Finish`; an unknown id is ignored.
    pub(crate) fn closed(&mut self, finish: OpFinish) -> Result<(), ServiceError> {
        if !matches!(
            finish.status.as_str(),
            status::OK | status::ERROR | status::CANCELLED
        ) {
            return Err(ServiceError::contract(format!(
                "{:?} is not a final status",
                finish.status
            )));
        }
        if let Some(op) = self.opened.remove(&finish.id) {
            op.finish(&finish.status, &finish.error);
        }
        Ok(())
    }

    /// Log rows keep no id of a gone connection.
    pub(crate) fn connections_removed(log: &Log, ids: Vec<String>) {
        if !ids.is_empty() {
            log.queue().submit(Job::ForgetConnections(ids), log.clock());
        }
    }
}
