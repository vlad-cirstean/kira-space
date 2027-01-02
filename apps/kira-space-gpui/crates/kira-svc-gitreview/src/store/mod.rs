//! Every read and write of `review.db`, over plain records. The file opens on the first request.

mod comments;
pub(crate) mod kept;
mod reaper;
mod removed;
mod working;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use kira_service::{Ctx, ServiceError};
use kira_svc_store::{Connection, Db, Transaction, reclaim};
use kira_wire::gitreview::LineRange;
use rusqlite::{OptionalExtension as _, params};
use tokio_util::sync::CancellationToken;

use self::kept::{Kept, kept};
use crate::db::Lazy;
use crate::error::ReviewError;
use crate::ranges::{normalize, range};
use crate::records::{ContentKind, FileRecord, Put};
use crate::snapshot::{compress, decompress};
use crate::sql;

pub use comments::{MAX_COMMENT_BYTES, normalize_body};
pub use reaper::IDLE_TTL;
pub(crate) use reaper::sweep;

type Hook = Box<dyn Fn(&str, &str) + Send + Sync>;

/// A branch's review session.
#[derive(Clone)]
pub(crate) struct Branch {
    pub repo: String,
    pub name: String,
}

impl Branch {
    pub(crate) fn new(repo: &str, name: &str) -> Self {
        Self {
            repo: repo.to_owned(),
            name: name.to_owned(),
        }
    }
}

pub struct Store {
    lazy: Arc<Lazy>,
    ctx: Ctx,
    stop: CancellationToken,
    hook: OnceLock<Hook>,
    this: std::sync::Weak<Store>,
}

pub(super) fn session_id(conn: &Connection, branch: &Branch) -> rusqlite::Result<Option<i64>> {
    let mut statement = conn.prepare_cached(sql::SESSION_ID)?;
    let found = statement.query_row([&branch.repo, &branch.name], |row| row.get(0));
    found.optional()
}

/// The branch's session, made on first use; either way it counts as used at `now`.
pub(super) fn upsert_session(
    tx: &Transaction<'_>,
    branch: &Branch,
    now: i64,
) -> rusqlite::Result<i64> {
    let mut statement = tx.prepare_cached(sql::UPSERT_SESSION)?;
    statement.execute(params![branch.repo, branch.name, now])?;
    // The id of an update is not the last inserted one, so it is read back.
    let mut statement = tx.prepare_cached(sql::SESSION_ID)?;
    statement.query_row([&branch.repo, &branch.name], |row| row.get(0))
}

/// The ranges of a session's files, by path.
pub(super) fn ranges_by_path(
    conn: &Connection,
    statement: &str,
    session: i64,
) -> rusqlite::Result<HashMap<String, Vec<LineRange>>> {
    let mut statement = conn.prepare_cached(statement)?;
    let mut rows = statement.query([session])?;
    let mut out: HashMap<String, Vec<LineRange>> = HashMap::new();
    while let Some(row) = rows.next()? {
        let found = range(row.get(1)?, row.get(2)?);
        out.entry(row.get(0)?).or_default().push(found);
    }
    Ok(out)
}

pub(super) fn ranges_of(
    conn: &Connection,
    statement: &str,
    session: i64,
    path: &str,
) -> rusqlite::Result<Vec<LineRange>> {
    let mut statement = conn.prepare_cached(statement)?;
    let rows = statement.query_map(params![session, path], |row| {
        Ok(range(row.get(0)?, row.get(1)?))
    })?;
    rows.collect()
}

/// Replaces a file's ranges.
pub(super) fn put_ranges(
    tx: &Transaction<'_>,
    (clear, add): (&str, &str),
    session: i64,
    path: &str,
    ranges: &[LineRange],
) -> rusqlite::Result<()> {
    tx.prepare_cached(clear)?.execute(params![session, path])?;
    let mut statement = tx.prepare_cached(add)?;
    for one in normalize(ranges) {
        statement.execute(params![session, path, one.start, one.end])?;
    }
    Ok(())
}

/// The snapshot of a text row; other kinds store none.
pub(super) fn content_of(
    kind: ContentKind,
    stored: Option<Vec<u8>>,
    length: i64,
) -> Result<Option<Vec<u8>>, ServiceError> {
    match stored {
        Some(stored) if kind == ContentKind::Text => Ok(Some(decompress(&stored, length)?)),
        _ => Ok(None),
    }
}

kept!(
    FileRecord,
    [FILES, FILE, RANGES, FILE_RANGES, DELETE_FILE],
    [
        path,
        state,
        reviewed_at_sha,
        reviewed_at,
        blob_oid,
        content_kind,
        content_bytes,
        line_count,
        removal_checked
    ]
);

impl Store {
    /// A store over the file at `path`, whose reaper runs on `ctx`'s backend.
    pub fn new(ctx: &Ctx, path: PathBuf) -> Arc<Self> {
        let ctx = ctx.detached();
        Arc::new_cyclic(|this| Self {
            lazy: Lazy::new(path),
            ctx,
            stop: CancellationToken::new(),
            hook: OnceLock::new(),
            this: this.clone(),
        })
    }

    /// Runs after a write that changed a comment; only the first hook is kept.
    pub fn on_comments(&self, hook: impl Fn(&str, &str) + Send + Sync + 'static) {
        self.hook.get_or_init(|| Box::new(hook));
    }

    pub(super) fn changed(&self, branch: &Branch) {
        if let Some(hook) = self.hook.get() {
            hook(&branch.repo, &branch.name);
        }
    }

    /// Every later call fails with [`ReviewError::StoreClosed`].
    pub fn close(&self) {
        self.stop.cancel();
        self.lazy.close();
    }

    pub(crate) fn now(&self) -> i64 {
        self.ctx.clock().now().timestamp().as_millisecond()
    }

    async fn db(&self, ctx: &Ctx) -> Result<Db, ReviewError> {
        let (db, opened) = self.lazy.db(ctx, self.now()).await?;
        if opened && let Some(this) = self.this.upgrade() {
            reaper::run(&this);
        }
        Ok(db)
    }

    pub(super) async fn read<T: Send + 'static>(
        &self,
        ctx: &Ctx,
        work: impl FnOnce(&Connection) -> Result<T, ServiceError> + Send + 'static,
    ) -> Result<T, ReviewError> {
        Ok(self.db(ctx).await?.read(ctx, work).await?)
    }

    pub(super) async fn write<T: Send + 'static>(
        &self,
        ctx: &Ctx,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, ServiceError> + Send + 'static,
    ) -> Result<T, ReviewError> {
        Ok(self.db(ctx).await?.write(ctx, work).await?)
    }

    /// [`Store::read`] of a branch that has a session; `None` otherwise.
    pub(super) async fn read_session<T: Send + 'static>(
        &self,
        ctx: &Ctx,
        branch: &Branch,
        work: impl FnOnce(&Connection, i64) -> Result<T, ServiceError> + Send + 'static,
    ) -> Result<Option<T>, ReviewError> {
        let branch = branch.clone();
        self.read(ctx, move |conn| match session_id(conn, &branch)? {
            Some(session) => work(conn, session).map(Some),
            None => Ok(None),
        })
        .await
    }

    /// [`Store::write`] that does nothing for a branch without a session.
    pub(super) async fn write_session<T: Send + 'static>(
        &self,
        ctx: &Ctx,
        branch: &Branch,
        work: impl FnOnce(&Transaction<'_>, i64) -> Result<T, ServiceError> + Send + 'static,
    ) -> Result<Option<T>, ReviewError> {
        let branch = branch.clone();
        self.write(ctx, move |tx| match session_id(tx, &branch)? {
            Some(session) => work(tx, session).map(Some),
            None => Ok(None),
        })
        .await
    }

    async fn records_of<R: Kept>(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
    ) -> Result<BTreeMap<String, R>, ReviewError> {
        let branch = Branch::new(repo, branch);
        let found = self.read_session(ctx, &branch, |conn, session| {
            let mut ranges = ranges_by_path(conn, R::RANGES, session)?;
            let mut statement = conn.prepare_cached(R::FILES)?;
            let rows = statement.query_map([session], R::read)?;
            let mut out = BTreeMap::new();
            for row in rows {
                let mut record = row?;
                record.set_ranges(ranges.remove(record.path()).unwrap_or_default());
                out.insert(record.path().to_owned(), record);
            }
            Ok(out)
        });
        Ok(found.await?.unwrap_or_default())
    }

    async fn record_of<R: Kept>(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        path: &str,
    ) -> Result<Option<(R, Option<Vec<u8>>)>, ReviewError> {
        let path = path.to_owned();
        let branch = Branch::new(repo, branch);
        let found = self.read_session(ctx, &branch, move |conn, session| {
            let mut statement = conn.prepare_cached(R::FILE)?;
            let row = statement.query_row(params![session, path], |row| {
                Ok((R::read(row)?, row.get::<_, Option<Vec<u8>>>(9)?))
            });
            let Some((mut record, stored)) = row.optional()? else {
                return Ok(None);
            };
            record.set_ranges(ranges_of(conn, R::FILE_RANGES, session, &path)?);
            let (kind, length) = record.stored();
            Ok(Some((record, content_of(kind, stored, length)?)))
        });
        Ok(found.await?.flatten())
    }

    async fn delete_of<R: Kept>(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        path: &str,
    ) -> Result<(), ReviewError> {
        let path = path.to_owned();
        let branch = Branch::new(repo, branch);
        self.write_session(ctx, &branch, move |tx, session| {
            tx.prepare_cached(R::DELETE)?
                .execute(params![session, path])?;
            Ok(())
        })
        .await?;
        Ok(())
    }

    /// Records by path, without their content: reading the blobs would move megabytes.
    pub async fn records(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
    ) -> Result<BTreeMap<String, FileRecord>, ReviewError> {
        self.records_of(ctx, repo, branch).await
    }

    /// One record, and its snapshot when it is text.
    pub async fn record(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        path: &str,
    ) -> Result<Option<(FileRecord, Option<Vec<u8>>)>, ReviewError> {
        self.record_of(ctx, repo, branch, path).await
    }

    /// Replaces every record and its ranges in one transaction.
    pub async fn put_many(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        items: Vec<Put<FileRecord>>,
    ) -> Result<(), ReviewError> {
        if items.is_empty() {
            return Ok(());
        }
        let packed = ctx.blocking(move || {
            items
                .into_iter()
                .map(|Put { record, content }| {
                    let packed = (record.content_kind == ContentKind::Text)
                        .then(|| compress(&content))
                        .transpose()?;
                    Ok((record, packed))
                })
                .collect::<Result<Vec<_>, ServiceError>>()
        });
        let packed = packed.await??;
        let (branch, now) = (Branch::new(repo, branch), self.now());
        self.write(ctx, move |tx| {
            let session = upsert_session(tx, &branch, now)?;
            for (record, content) in packed {
                tx.prepare_cached(sql::UPSERT_FILE)?.execute(params![
                    session,
                    record.path,
                    record.state,
                    record.reviewed_at_sha,
                    record.reviewed_at,
                    record.blob_oid,
                    record.content_kind,
                    record.content_bytes,
                    record.line_count,
                    content,
                ])?;
                put_ranges(
                    tx,
                    (sql::CLEAR_RANGES, sql::ADD_RANGE),
                    session,
                    &record.path,
                    &record.ranges,
                )?;
            }
            Ok(())
        })
        .await
    }

    /// Drops a file's record and ranges; the session stays, for the reaper.
    pub async fn delete(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        path: &str,
    ) -> Result<(), ReviewError> {
        self.delete_of::<FileRecord>(ctx, repo, branch, path).await
    }

    /// Counts the session as used now; never makes one.
    pub async fn touch(&self, ctx: &Ctx, repo: &str, branch: &str) -> Result<(), ReviewError> {
        let (branch, now) = (Branch::new(repo, branch), self.now());
        self.write(ctx, move |tx| {
            tx.prepare_cached(sql::TOUCH)?
                .execute(params![branch.repo, branch.name, now])?;
            Ok(())
        })
        .await
    }

    /// A pinned session outlives the idle sweep and [`Store::purge`]. Pinning makes the session,
    /// unpinning never does.
    pub async fn set_pinned(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        pinned: bool,
    ) -> Result<(), ReviewError> {
        let (branch, now) = (Branch::new(repo, branch), self.now());
        self.write(ctx, move |tx| {
            if pinned {
                upsert_session(tx, &branch, now)?;
            }
            tx.prepare_cached(sql::SET_PINNED)?.execute(params![
                branch.repo,
                branch.name,
                pinned
            ])?;
            Ok(())
        })
        .await
    }

    /// Renames the session of `from` when only it has one, so a branch that gains or loses a local
    /// ref keeps its comments, marks and pin.
    pub async fn adopt_session(
        &self,
        ctx: &Ctx,
        repo: &str,
        from: &str,
        to: &str,
    ) -> Result<(), ReviewError> {
        if from == to {
            return Ok(());
        }
        let (branch, to) = (Branch::new(repo, from), to.to_owned());
        let renamed = Branch::new(repo, &to);
        let moved = self.write(ctx, move |tx| {
            let mut statement = tx.prepare_cached(sql::ADOPT_SESSION)?;
            Ok(statement.execute(params![branch.repo, branch.name, to])?)
        });
        if moved.await? > 0 {
            self.changed(&renamed);
        }
        Ok(())
    }

    pub(super) async fn names(
        &self,
        ctx: &Ctx,
        statement: &'static str,
        repo: &str,
    ) -> Result<Vec<String>, ReviewError> {
        let repo = repo.to_owned();
        self.read(ctx, move |conn| {
            let mut statement = conn.prepare_cached(statement)?;
            let rows = statement.query_map([repo], |row| row.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    /// Every branch of the repository with a session.
    pub async fn branches(&self, ctx: &Ctx, repo: &str) -> Result<Vec<String>, ReviewError> {
        self.names(ctx, sql::BRANCHES, repo).await
    }

    /// Drops the branch's unpinned session at once, idle or not.
    pub async fn purge(&self, ctx: &Ctx, repo: &str, branch: &str) -> Result<(), ReviewError> {
        let branch = Branch::new(repo, branch);
        let dropped = self.write(ctx, move |tx| {
            let mut statement = tx.prepare_cached(sql::PURGE)?;
            Ok(statement.execute([&branch.repo, &branch.name])?)
        });
        if dropped.await? > 0 {
            self.read(ctx, |conn| Ok(reclaim(conn)?)).await?;
        }
        Ok(())
    }

    /// Drops the sessions idle for [`IDLE_TTL`] and answers how many.
    pub async fn sweep(&self, ctx: &Ctx) -> Result<usize, ReviewError> {
        let now = self.now();
        let dropped = self.write(ctx, move |tx| Ok(sweep(tx, now)?)).await?;
        if dropped > 0 {
            self.read(ctx, |conn| Ok(reclaim(conn)?)).await?;
        }
        Ok(dropped)
    }
}
