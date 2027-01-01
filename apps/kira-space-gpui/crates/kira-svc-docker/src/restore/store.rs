//! The snapshots in `kira.db`.

use kira_service::{Ctx, ServiceError};
use kira_svc_store::{Connection, Db};

use super::sql;
use super::{Entry, Snapshot, Tracking};

#[derive(Clone)]
pub(super) struct Store {
    db: Db,
}

fn state_text(state: Tracking) -> &'static str {
    match state {
        Tracking::Tracking => "tracking",
        Tracking::Pending => "pending",
    }
}

fn read(conn: &Connection, engine_id: &str) -> Result<Option<Snapshot>, ServiceError> {
    let mut engine = conn.prepare_cached(sql::ENGINE_LOAD)?;
    let mut rows = engine.query([engine_id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let pending = row.get::<_, String>(4)? == state_text(Tracking::Pending);
    let mut snapshot = Snapshot {
        engine_id: engine_id.to_owned(),
        context: row.get(0)?,
        host: row.get(1)?,
        boot_id: row.get(2)?,
        boot_at: row.get(3)?,
        state: if pending {
            Tracking::Pending
        } else {
            Tracking::Tracking
        },
        detected_at: row.get::<_, Option<i64>>(5)?.unwrap_or_default(),
        updated_at: row.get(6)?,
        entries: Vec::new(),
    };
    let mut entries = conn.prepare_cached(sql::ENTRIES_LOAD)?;
    let found = entries.query_map([engine_id], |row| {
        Ok(Entry {
            id: row.get(0)?,
            name: row.get(1)?,
            image: row.get(2)?,
            compose_project: row.get(3)?,
            compose_service: row.get(4)?,
            depends_on: row.get(5)?,
            restart_policy: row.get(6)?,
            added_at: row.get(7)?,
            stopped_seen_at: row.get::<_, Option<i64>>(8)?.unwrap_or_default(),
        })
    })?;
    snapshot.entries = found.collect::<Result<_, _>>()?;
    Ok(Some(snapshot))
}

/// 0 is no time.
fn time(at: i64) -> Option<i64> {
    (at != 0).then_some(at)
}

fn write(conn: &Connection, s: &Snapshot) -> Result<(), ServiceError> {
    conn.prepare_cached(sql::ENGINE_SAVE)?.execute((
        &s.engine_id,
        &s.context,
        &s.host,
        &s.boot_id,
        s.boot_at,
        state_text(s.state),
        time(s.detected_at),
        s.updated_at,
    ))?;
    conn.prepare_cached(sql::ENTRIES_DELETE)?
        .execute([&s.engine_id])?;
    let mut insert = conn.prepare_cached(sql::ENTRY_INSERT)?;
    for e in &s.entries {
        insert.execute((
            &s.engine_id,
            &e.id,
            &e.name,
            &e.image,
            &e.compose_project,
            &e.compose_service,
            &e.depends_on,
            &e.restart_policy,
            e.added_at,
            time(e.stopped_seen_at),
        ))?;
    }
    Ok(())
}

impl Store {
    pub(super) fn new(db: Db) -> Self {
        Self { db }
    }

    pub(super) async fn load(
        &self,
        ctx: &Ctx,
        engine_id: String,
    ) -> Result<Option<Snapshot>, ServiceError> {
        self.db.read(ctx, move |conn| read(conn, &engine_id)).await
    }

    pub(super) async fn save(&self, ctx: &Ctx, snapshot: Snapshot) -> Result<(), ServiceError> {
        self.db.write(ctx, move |tx| write(tx, &snapshot)).await
    }

    /// Drops the engines not seen since `before`.
    pub(super) async fn prune(&self, ctx: &Ctx, before: i64) -> Result<(), ServiceError> {
        self.db
            .write(ctx, move |tx| {
                tx.prepare_cached(sql::PRUNE)?.execute([before])?;
                Ok(())
            })
            .await
    }
}
