//! Marks made against uncommitted content, beside the committed records.

use std::collections::BTreeMap;

use kira_service::{Ctx, ServiceError};
use rusqlite::params;

use super::kept::kept;
use super::{Branch, Store, put_ranges, upsert_session};
use crate::error::ReviewError;
use crate::records::{ContentKind, Put, WorkingRecord};
use crate::snapshot::compress;
use crate::sql;

kept!(
    WorkingRecord,
    [
        WORKING_FILES,
        WORKING_FILE,
        WORKING_RANGES,
        WORKING_FILE_RANGES,
        DELETE_WORKING
    ],
    [
        path,
        state,
        head_sha,
        reviewed_at,
        content_hash,
        content_kind,
        content_bytes,
        line_count,
        removal_checked
    ]
);

impl Store {
    /// Records by path, without their content.
    pub async fn working_records(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
    ) -> Result<BTreeMap<String, WorkingRecord>, ReviewError> {
        self.records_of(ctx, repo, branch).await
    }

    pub async fn working_record(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        path: &str,
    ) -> Result<Option<(WorkingRecord, Option<Vec<u8>>)>, ReviewError> {
        self.record_of(ctx, repo, branch, path).await
    }

    /// Replaces a file's record and ranges, making the session.
    pub async fn put_working(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        item: Put<WorkingRecord>,
    ) -> Result<(), ReviewError> {
        let Put { record, content } = item;
        let packed = (record.content_kind == ContentKind::Text)
            .then_some(content)
            .map(|content| ctx.blocking(move || compress(&content)));
        let content = match packed {
            Some(packed) => Some(packed.await?.map_err(ServiceError::from)?),
            None => None,
        };
        let (branch, now) = (Branch::new(repo, branch), self.now());
        self.write(ctx, move |tx| {
            let session = upsert_session(tx, &branch, now)?;
            tx.prepare_cached(sql::UPSERT_WORKING)?.execute(params![
                session,
                record.path,
                record.state,
                record.head_sha,
                record.reviewed_at,
                record.content_hash,
                record.content_kind,
                record.content_bytes,
                record.line_count,
                content,
            ])?;
            put_ranges(
                tx,
                (sql::CLEAR_WORKING_RANGES, sql::ADD_WORKING_RANGE),
                session,
                &record.path,
                &record.ranges,
            )?;
            Ok(())
        })
        .await
    }

    pub async fn delete_working(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        path: &str,
    ) -> Result<(), ReviewError> {
        self.delete_of::<WorkingRecord>(ctx, repo, branch, path)
            .await
    }
}
