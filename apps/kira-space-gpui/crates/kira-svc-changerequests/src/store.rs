//! `git_host_change_requests` and `git_host_sync_state`, keyed by repository so that clones share
//! rows.

use kira_service::{Ctx, ServiceError};
use kira_svc_githost::ChangeRequest;
use kira_svc_store::Db;
use rusqlite::{Connection, OptionalExtension, Params, Row, params};

use crate::sql;

/// One cached change request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    pub request: ChangeRequest,
    /// Unix milliseconds.
    pub synced_at: i64,
}

/// One repository's sync position; times are Unix milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncState {
    /// The host account the rows were read as.
    pub account: String,
    pub watermark_updated_at: i64,
    pub etag: String,
    pub last_full_sync_at: i64,
    pub last_delta_at: i64,
    pub last_checks_at: i64,
    pub backfill_cursor: String,
    pub backfill_complete: bool,
    pub schema_version: i64,
    pub delta_floor: i64,
}

fn read_row(row: &Row<'_>) -> rusqlite::Result<Stored> {
    Ok(Stored {
        request: ChangeRequest {
            number: row.get(0)?,
            node_id: row.get(1)?,
            head_ref: row.get(2)?,
            head_owner: row.get(3)?,
            head_sha: row.get(4)?,
            base_ref: row.get(5)?,
            state: row.get(6)?,
            draft: row.get(7)?,
            title: row.get(8)?,
            url: row.get(9)?,
            review_decision: row.get(10)?,
            checks_state: row.get(11)?,
            updated_at: row.get(12)?,
            mergeable: row.get(14)?,
            auto_merge: row.get(15)?,
            comments: row.get(16)?,
            reviews: row.get(17)?,
        },
        synced_at: row.get(13)?,
    })
}

fn rows(conn: &Connection, sql: &str, by: impl Params) -> Result<Vec<Stored>, ServiceError> {
    let mut statement = conn.prepare_cached(sql)?;
    let found = statement
        .query_map(by, read_row)?
        .collect::<Result<_, _>>()?;
    Ok(found)
}

#[derive(Clone)]
pub struct Store {
    db: Db,
}

impl Store {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Writes `found` in one transaction; how many were new or changed, `synced_at` aside.
    pub async fn upsert(
        &self,
        ctx: &Ctx,
        repo_key: String,
        found: Vec<Stored>,
    ) -> Result<usize, ServiceError> {
        if found.is_empty() {
            return Ok(0);
        }
        self.db
            .write(ctx, move |tx| {
                let mut statement = tx.prepare_cached(sql::UPSERT)?;
                let mut changed = 0;
                for Stored { request, synced_at } in &found {
                    changed += statement.execute(params![
                        repo_key,
                        request.number,
                        request.node_id,
                        request.head_ref,
                        request.head_owner,
                        request.head_sha,
                        request.base_ref,
                        request.state,
                        request.draft,
                        request.title,
                        request.url,
                        request.review_decision,
                        request.checks_state,
                        request.updated_at,
                        synced_at,
                        request.mergeable,
                        request.auto_merge,
                        request.comments,
                        request.reviews,
                    ])?;
                }
                Ok(changed)
            })
            .await
    }

    /// Whether the row existed.
    pub async fn delete(
        &self,
        ctx: &Ctx,
        repo_key: String,
        number: i64,
    ) -> Result<bool, ServiceError> {
        self.db
            .write(ctx, move |tx| {
                Ok(tx.execute(sql::DELETE, params![repo_key, number])? > 0)
            })
            .await
    }

    /// Each head branch's newest row among those whose head lives in `head_owner`'s repository,
    /// newest first.
    pub async fn newest_per_branch(
        &self,
        ctx: &Ctx,
        repo_key: String,
        head_owner: String,
    ) -> Result<Vec<Stored>, ServiceError> {
        self.db
            .read(ctx, move |conn| {
                rows(conn, sql::NEWEST_PER_BRANCH, params![repo_key, head_owner])
            })
            .await
    }

    /// One head branch's rows, newest first.
    pub async fn for_branch(
        &self,
        ctx: &Ctx,
        repo_key: String,
        head_owner: String,
        head_ref: String,
    ) -> Result<Vec<Stored>, ServiceError> {
        self.db
            .read(ctx, move |conn| {
                rows(conn, sql::BY_HEAD, params![repo_key, head_owner, head_ref])
            })
            .await
    }

    /// Every open row of the repository, any head owner.
    pub async fn open(&self, ctx: &Ctx, repo_key: String) -> Result<Vec<Stored>, ServiceError> {
        self.db
            .read(ctx, move |conn| rows(conn, sql::OPEN, params![repo_key]))
            .await
    }

    /// `None` when never synced.
    pub async fn sync_state(
        &self,
        ctx: &Ctx,
        repo_key: String,
    ) -> Result<Option<SyncState>, ServiceError> {
        self.db
            .read(ctx, move |conn| {
                let found = conn.query_row(sql::SYNC_STATE, params![repo_key], |row| {
                    Ok(SyncState {
                        account: row.get(0)?,
                        watermark_updated_at: row.get(1)?,
                        etag: row.get(2)?,
                        last_full_sync_at: row.get(3)?,
                        last_delta_at: row.get(4)?,
                        last_checks_at: row.get(5)?,
                        backfill_cursor: row.get(6)?,
                        backfill_complete: row.get(7)?,
                        schema_version: row.get(8)?,
                        delta_floor: row.get(9)?,
                    })
                });
                Ok(found.optional()?)
            })
            .await
    }

    pub async fn put_sync_state(
        &self,
        ctx: &Ctx,
        repo_key: String,
        state: SyncState,
    ) -> Result<(), ServiceError> {
        let now = ctx.clock().now().timestamp().as_millisecond();
        self.db
            .write(ctx, move |tx| {
                tx.execute(
                    sql::PUT_SYNC_STATE,
                    params![
                        repo_key,
                        state.account,
                        state.watermark_updated_at,
                        state.etag,
                        state.last_full_sync_at,
                        state.last_delta_at,
                        state.last_checks_at,
                        state.backfill_cursor,
                        state.backfill_complete,
                        state.schema_version,
                        now,
                        state.delta_floor,
                    ],
                )?;
                Ok(())
            })
            .await
    }

    /// Removes the repository's rows and sync state.
    pub async fn drop_repo(&self, ctx: &Ctx, repo_key: String) -> Result<(), ServiceError> {
        self.db
            .write(ctx, move |tx| {
                tx.execute(sql::DROP_ROWS, params![repo_key])?;
                tx.execute(sql::DROP_STATE, params![repo_key])?;
                Ok(())
            })
            .await
    }

    /// Drops every repository with no sync state write since `before` (Unix milliseconds).
    pub async fn prune_idle(&self, ctx: &Ctx, before: i64) -> Result<(), ServiceError> {
        self.db
            .write(ctx, move |tx| {
                // Rows first: the state table selects the repositories.
                tx.execute(sql::PRUNE_ROWS, params![before])?;
                tx.execute(sql::PRUNE_STATE, params![before])?;
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use kira_service::testkit;
    use kira_svc_store::steps::KIRA;

    use super::*;

    #[test]
    fn the_statements_of_this_crate_prepare() {
        kira_svc_store::testkit::check(sql::ALL).unwrap();
    }

    fn plan(conn: &Connection, sql: &str) -> String {
        let mut statement = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        // Unbound: the plan does not depend on the values.
        let mut found = statement.raw_query();
        let mut lines = Vec::new();
        while let Some(row) = found.next().unwrap() {
            lines.push(row.get::<_, String>(3).unwrap());
        }
        lines.join("\n")
    }

    /// Runs `test` on a fresh store.
    fn on_store<F>(test: impl FnOnce(Store, Ctx) -> F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let (_backend, ctx) = testkit::start(Vec::new()).unwrap();
        let store = Store::new(Db::new(kira_svc_store::testkit::fresh(KIRA).unwrap()));
        testkit::wait(&ctx, test(store, ctx.child())).unwrap();
    }

    /// The index lacks the trailing tiebreak, so sorting the last term of one range is expected;
    /// a full sort is not.
    #[test]
    fn the_hot_reads_use_their_indexes() {
        let conn = kira_svc_store::testkit::fresh(KIRA).unwrap();
        let by_head = plan(&conn, sql::BY_HEAD);
        assert!(
            by_head.contains(
                "USING INDEX git_host_change_requests_head (repo_key=? AND head_owner=? AND head_ref=?)"
            ),
            "{by_head}"
        );
        assert!(!by_head.contains("TEMP B-TREE FOR ORDER BY"), "{by_head}");
        let open = plan(&conn, sql::OPEN);
        assert!(
            open.contains("USING INDEX git_host_change_requests_open (repo_key=?)"),
            "{open}"
        );
    }

    /// A repository in its first backfill has every sync time 0 but fresh writes.
    #[test]
    fn pruning_keeps_an_active_backfill() {
        on_store(|store, call| async move {
            let state = SyncState {
                account: "a".into(),
                backfill_cursor: "c1".into(),
                ..SyncState::default()
            };
            let key = || "b".to_owned();
            let now = call.clock().now().timestamp().as_millisecond();
            store
                .put_sync_state(&call, key(), state.clone())
                .await
                .unwrap();
            store.prune_idle(&call, now - 3_600_000).await.unwrap();
            assert_eq!(store.sync_state(&call, key()).await.unwrap(), Some(state));
            store.prune_idle(&call, now + 3_600_000).await.unwrap();
            assert_eq!(store.sync_state(&call, key()).await.unwrap(), None);
        });
    }

    #[test]
    fn an_upsert_counts_only_what_changed() {
        on_store(|store, call| async move {
            let row = |number, updated_at, synced_at| Stored {
                request: ChangeRequest {
                    number,
                    head_ref: "topic".into(),
                    head_owner: "Acme".into(),
                    state: "open".into(),
                    updated_at,
                    ..ChangeRequest::default()
                },
                synced_at,
            };
            let key = || "r".to_owned();
            let write = |rows| store.upsert(&call, key(), rows);
            assert_eq!(write(vec![row(1, 10, 1), row(2, 20, 1)]).await.unwrap(), 2);
            assert_eq!(
                write(vec![row(1, 10, 2)]).await.unwrap(),
                0,
                "only synced_at"
            );
            assert_eq!(write(vec![row(1, 30, 3)]).await.unwrap(), 1);
            let newest = store
                .newest_per_branch(&call, key(), "acme".into())
                .await
                .unwrap();
            assert_eq!(newest, [row(1, 30, 3)], "one per branch, owner in any case");
            assert!(store.delete(&call, key(), 1).await.unwrap());
            assert!(!store.delete(&call, key(), 1).await.unwrap());
        });
    }
}
