//! Reviewed lines that left a file, kept until dismissed.

use kira_base::ids::new_id;
use kira_service::{Ctx, ServiceError};
use kira_svc_store::Transaction;
use kira_wire::gitreview::LineRange;
use rusqlite::params;

use super::{Branch, Store, session_id};
use crate::error::ReviewError;
use crate::ranges::{range, subtract};
use crate::records::{ContentKind, Origin, RemovedBlock, RemovedSource};
use crate::snapshot::{compress, decompress, snapshot_lines};
use crate::sql;

struct NewRow {
    start: i64,
    end: i64,
    bytes: i64,
    content: Option<Vec<u8>>,
}

fn stored_ranges(
    tx: &Transaction<'_>,
    session: i64,
    source: &RemovedSource,
) -> rusqlite::Result<Vec<LineRange>> {
    let mut statement = tx.prepare_cached(sql::REMOVED_RANGES)?;
    let key = params![
        session,
        source.origin,
        source.path,
        source.reviewed_at,
        source.snapshot_key
    ];
    let rows = statement.query_map(key, |row| Ok(range(row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

impl Store {
    /// Stores the rows `plan` makes of what this source already has; dismissed rows count, so none
    /// comes back. Nothing without a session.
    async fn capture(
        &self,
        ctx: &Ctx,
        branch: &Branch,
        source: RemovedSource,
        plan: impl FnOnce(&[LineRange]) -> Result<Vec<NewRow>, ServiceError> + Send + 'static,
    ) -> Result<usize, ReviewError> {
        let (branch, now) = (branch.clone(), self.now());
        self.write(ctx, move |tx| {
            let Some(session) = session_id(tx, &branch)? else {
                return Ok(0);
            };
            let fresh = plan(&stored_ranges(tx, session, &source)?)?;
            let added = fresh.len();
            let mut statement = tx.prepare_cached(sql::ADD_REMOVED)?;
            for row in fresh {
                statement.execute(params![
                    new_id(),
                    session,
                    source.origin,
                    source.path,
                    source.reviewed_at,
                    source.reviewed_at_sha,
                    source.snapshot_key,
                    source.content_kind,
                    row.start,
                    row.end,
                    row.bytes,
                    row.content,
                    now,
                ])?;
            }
            Ok(added)
        })
        .await
    }

    /// Stores the lines of `ranges` not yet stored for `source`, with their text from `content`.
    pub async fn capture_removed(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        source: RemovedSource,
        ranges: Vec<LineRange>,
        content: Vec<u8>,
    ) -> Result<usize, ReviewError> {
        let branch = Branch::new(repo, branch);
        self.capture(ctx, &branch, source, move |stored| {
            let fresh = subtract(&ranges, stored);
            fresh
                .iter()
                .map(|one| {
                    let text = snapshot_lines(&content, one);
                    Ok(NewRow {
                        start: one.start,
                        end: one.end,
                        bytes: i64::try_from(text.len()).unwrap_or(i64::MAX),
                        content: Some(compress(&text)?),
                    })
                })
                .collect()
        })
        .await
    }

    /// Stores one row without lines or text, for a file that is no text, unless `source` has one.
    pub async fn capture_removed_file(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        source: RemovedSource,
    ) -> Result<usize, ReviewError> {
        let branch = Branch::new(repo, branch);
        self.capture(ctx, &branch, source, |stored| {
            let row = stored.is_empty().then_some(NewRow {
                start: 0,
                end: 0,
                bytes: 0,
                content: None,
            });
            Ok(row.into_iter().collect())
        })
        .await
    }

    /// The branch's blocks not dismissed, by path, origin and first line.
    pub async fn removed(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
    ) -> Result<Vec<RemovedBlock>, ReviewError> {
        let branch = Branch::new(repo, branch);
        let found = self.read_session(ctx, &branch, |conn, session| {
            let mut statement = conn.prepare_cached(sql::REMOVED)?;
            let mut rows = statement.query([session])?;
            let mut out = Vec::new();
            while let Some(row) = rows.next()? {
                let content_kind: ContentKind = row.get(5)?;
                let (start, end): (i64, i64) = (row.get(6)?, row.get(7)?);
                let length: i64 = row.get(8)?;
                let stored: Option<Vec<u8>> = row.get(9)?;
                out.push(RemovedBlock {
                    id: row.get(0)?,
                    origin: row.get(1)?,
                    path: row.get(2)?,
                    reviewed_at: row.get(3)?,
                    reviewed_at_sha: row.get(4)?,
                    content_kind,
                    range: (content_kind == ContentKind::Text || start > 0)
                        .then(|| range(start, end)),
                    text: stored
                        .map(|stored| decompress(&stored, length))
                        .transpose()?,
                    removed_at: row.get(10)?,
                });
            }
            Ok(out)
        });
        Ok(found.await?.unwrap_or_default())
    }

    /// Hides these blocks of the branch for good and drops their text; other branches' ids match
    /// nothing.
    pub async fn dismiss_removed(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        ids: Vec<String>,
    ) -> Result<usize, ReviewError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let (branch, now) = (Branch::new(repo, branch), self.now());
        let dismissed = self.write_session(ctx, &branch, move |tx, session| {
            let mut statement = tx.prepare_cached(sql::DISMISS_REMOVED)?;
            let mut dismissed = 0;
            for id in ids {
                dismissed += statement.execute(params![now, session, id])?;
            }
            Ok(dismissed)
        });
        Ok(dismissed.await?.unwrap_or_default())
    }

    /// Records what was last searched for removed lines; nothing after a new mark.
    pub async fn set_removal_checked(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        source: (Origin, &str, i64),
        key: &str,
    ) -> Result<(), ReviewError> {
        let (origin, path, reviewed_at) = source;
        let statement = match origin {
            Origin::Commit => sql::CHECKED_FILE,
            Origin::Working => sql::CHECKED_WORKING,
        };
        let (path, key) = (path.to_owned(), key.to_owned());
        let branch = Branch::new(repo, branch);
        self.write_session(ctx, &branch, move |tx, session| {
            tx.prepare_cached(statement)?
                .execute(params![session, path, reviewed_at, key])?;
            Ok(())
        })
        .await?;
        Ok(())
    }
}
