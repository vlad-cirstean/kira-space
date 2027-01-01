macro_rules! columns {
    () => {
        "number, node_id, head_ref, head_owner, head_sha, base_ref, state, draft, title, url, \
         review_decision, checks_state, updated_at, synced_at, mergeable, auto_merge, \
         comment_count, review_count"
    };
}

/// A repository idle since `?1`; rows of the state table pick them.
macro_rules! idle {
    () => {
        "SELECT repo_key FROM git_host_sync_state \
         WHERE max(last_full_sync_at, last_delta_at, last_checks_at, updated_at) < ?1"
    };
}

kira_svc_store::statements! {
    UPSERT = concat!(
        "INSERT INTO git_host_change_requests (repo_key, ", columns!(), ") \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19) \
         ON CONFLICT (repo_key, number) DO UPDATE SET \
         node_id = excluded.node_id, head_ref = excluded.head_ref, head_owner = excluded.head_owner, \
         head_sha = excluded.head_sha, base_ref = excluded.base_ref, state = excluded.state, \
         draft = excluded.draft, title = excluded.title, url = excluded.url, \
         review_decision = excluded.review_decision, checks_state = excluded.checks_state, \
         updated_at = excluded.updated_at, synced_at = excluded.synced_at, \
         mergeable = excluded.mergeable, auto_merge = excluded.auto_merge, \
         comment_count = excluded.comment_count, review_count = excluded.review_count \
         WHERE node_id IS NOT excluded.node_id OR head_ref IS NOT excluded.head_ref \
         OR head_owner IS NOT excluded.head_owner OR head_sha IS NOT excluded.head_sha \
         OR base_ref IS NOT excluded.base_ref OR state IS NOT excluded.state \
         OR draft IS NOT excluded.draft OR title IS NOT excluded.title OR url IS NOT excluded.url \
         OR review_decision IS NOT excluded.review_decision \
         OR checks_state IS NOT excluded.checks_state OR updated_at IS NOT excluded.updated_at \
         OR mergeable IS NOT excluded.mergeable OR auto_merge IS NOT excluded.auto_merge \
         OR comment_count IS NOT excluded.comment_count \
         OR review_count IS NOT excluded.review_count"
    );
    DELETE = "DELETE FROM git_host_change_requests WHERE repo_key = ?1 AND number = ?2";
    NEWEST_PER_BRANCH = concat!(
        "SELECT ", columns!(), " FROM (SELECT ", columns!(), ", row_number() OVER \
         (PARTITION BY head_ref ORDER BY updated_at DESC, number DESC) AS rn \
         FROM git_host_change_requests WHERE repo_key = ?1 AND head_owner = ?2) \
         WHERE rn = 1 ORDER BY updated_at DESC, number DESC"
    );
    BY_HEAD = concat!(
        "SELECT ", columns!(), " FROM git_host_change_requests \
         WHERE repo_key = ?1 AND head_owner = ?2 AND head_ref = ?3 \
         ORDER BY updated_at DESC, number DESC"
    );
    OPEN = concat!(
        "SELECT ", columns!(), " FROM git_host_change_requests \
         WHERE repo_key = ?1 AND state = 'open' ORDER BY updated_at DESC, number DESC"
    );
    SYNC_STATE = "SELECT account, watermark_updated_at, etag, last_full_sync_at, last_delta_at, \
        last_checks_at, backfill_cursor, backfill_complete, schema_version, delta_floor \
        FROM git_host_sync_state WHERE repo_key = ?1";
    PUT_SYNC_STATE = "INSERT INTO git_host_sync_state (repo_key, account, watermark_updated_at, etag, \
        last_full_sync_at, last_delta_at, last_checks_at, backfill_cursor, backfill_complete, \
        schema_version, updated_at, delta_floor) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
        ON CONFLICT (repo_key) DO UPDATE SET account = excluded.account, \
        watermark_updated_at = excluded.watermark_updated_at, etag = excluded.etag, \
        last_full_sync_at = excluded.last_full_sync_at, last_delta_at = excluded.last_delta_at, \
        last_checks_at = excluded.last_checks_at, backfill_cursor = excluded.backfill_cursor, \
        backfill_complete = excluded.backfill_complete, schema_version = excluded.schema_version, \
        updated_at = excluded.updated_at, delta_floor = excluded.delta_floor";
    DROP_ROWS = "DELETE FROM git_host_change_requests WHERE repo_key = ?1";
    DROP_STATE = "DELETE FROM git_host_sync_state WHERE repo_key = ?1";
    PRUNE_ROWS = concat!("DELETE FROM git_host_change_requests WHERE repo_key IN (", idle!(), ")");
    PRUNE_STATE = concat!("DELETE FROM git_host_sync_state WHERE repo_key IN (", idle!(), ")");
}
