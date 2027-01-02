//! Every statement of `review.db`.

kira_svc_store::statements! {
    SESSION_ID = "SELECT id FROM review_session WHERE repo_id = ?1 AND branch = ?2";
    UPSERT_SESSION = "INSERT INTO review_session (repo_id, branch, created_at, last_used_at) \
        VALUES (?1, ?2, ?3, ?3) \
        ON CONFLICT (repo_id, branch) DO UPDATE SET last_used_at = excluded.last_used_at";
    TOUCH = "UPDATE review_session SET last_used_at = ?3 WHERE repo_id = ?1 AND branch = ?2";
    SET_PINNED = "UPDATE review_session SET pinned = ?3 WHERE repo_id = ?1 AND branch = ?2";
    ADOPT_SESSION = "UPDATE review_session SET branch = ?3 WHERE repo_id = ?1 AND branch = ?2 \
        AND NOT EXISTS (SELECT 1 FROM review_session WHERE repo_id = ?1 AND branch = ?3)";
    BRANCHES = "SELECT branch FROM review_session WHERE repo_id = ?1";
    COMMENTED_BRANCHES = "SELECT DISTINCT s.branch FROM review_session s \
        JOIN review_comment c ON c.session_id = s.id WHERE s.repo_id = ?1";
    PURGE = "DELETE FROM review_session WHERE repo_id = ?1 AND branch = ?2 AND pinned = 0";
    SWEEP = "DELETE FROM review_session WHERE last_used_at < ?1 AND pinned = 0";

    FILES = "SELECT path, state, reviewed_at_sha, reviewed_at, blob_oid, content_kind, \
        content_bytes, line_count, removal_checked FROM review_file WHERE session_id = ?1";
    FILE = "SELECT path, state, reviewed_at_sha, reviewed_at, blob_oid, content_kind, \
        content_bytes, line_count, removal_checked, content FROM review_file \
        WHERE session_id = ?1 AND path = ?2";
    UPSERT_FILE = "INSERT INTO review_file (session_id, path, state, reviewed_at_sha, \
        reviewed_at, blob_oid, content_kind, content_bytes, line_count, content) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
        ON CONFLICT (session_id, path) DO UPDATE SET state = excluded.state, \
        reviewed_at_sha = excluded.reviewed_at_sha, reviewed_at = excluded.reviewed_at, \
        blob_oid = excluded.blob_oid, content_kind = excluded.content_kind, \
        content_bytes = excluded.content_bytes, line_count = excluded.line_count, \
        content = excluded.content, removal_checked = ''";
    DELETE_FILE = "DELETE FROM review_file WHERE session_id = ?1 AND path = ?2";
    RANGES = "SELECT path, start_line, end_line FROM review_range WHERE session_id = ?1 \
        ORDER BY path, start_line";
    FILE_RANGES = "SELECT start_line, end_line FROM review_range \
        WHERE session_id = ?1 AND path = ?2 ORDER BY start_line";
    CLEAR_RANGES = "DELETE FROM review_range WHERE session_id = ?1 AND path = ?2";
    ADD_RANGE = "INSERT INTO review_range (session_id, path, start_line, end_line) \
        VALUES (?1, ?2, ?3, ?4)";
    CHECKED_FILE = "UPDATE review_file SET removal_checked = ?4 \
        WHERE session_id = ?1 AND path = ?2 AND reviewed_at = ?3";

    WORKING_FILES = "SELECT path, state, head_sha, reviewed_at, content_hash, content_kind, \
        content_bytes, line_count, removal_checked FROM review_working_file WHERE session_id = ?1";
    WORKING_FILE = "SELECT path, state, head_sha, reviewed_at, content_hash, content_kind, \
        content_bytes, line_count, removal_checked, content FROM review_working_file \
        WHERE session_id = ?1 AND path = ?2";
    UPSERT_WORKING = "INSERT INTO review_working_file (session_id, path, state, head_sha, \
        reviewed_at, content_hash, content_kind, content_bytes, line_count, content) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
        ON CONFLICT (session_id, path) DO UPDATE SET state = excluded.state, \
        head_sha = excluded.head_sha, reviewed_at = excluded.reviewed_at, \
        content_hash = excluded.content_hash, content_kind = excluded.content_kind, \
        content_bytes = excluded.content_bytes, line_count = excluded.line_count, \
        content = excluded.content, removal_checked = ''";
    DELETE_WORKING = "DELETE FROM review_working_file WHERE session_id = ?1 AND path = ?2";
    WORKING_RANGES = "SELECT path, start_line, end_line FROM review_working_range \
        WHERE session_id = ?1 ORDER BY path, start_line";
    WORKING_FILE_RANGES = "SELECT start_line, end_line FROM review_working_range \
        WHERE session_id = ?1 AND path = ?2 ORDER BY start_line";
    CLEAR_WORKING_RANGES = "DELETE FROM review_working_range \
        WHERE session_id = ?1 AND path = ?2";
    ADD_WORKING_RANGE = "INSERT INTO review_working_range (session_id, path, start_line, \
        end_line) VALUES (?1, ?2, ?3, ?4)";
    CHECKED_WORKING = "UPDATE review_working_file SET removal_checked = ?4 \
        WHERE session_id = ?1 AND path = ?2 AND reviewed_at = ?3";

    COMMENTS = "SELECT id, path, start_line, end_line, body, anchor_sha, anchor_blob_oid, \
        created_at, kind, state, sent_at, origin, anchor_content FROM review_comment \
        WHERE session_id = ?1 ORDER BY path, start_line, end_line, created_at, id";
    UNSENT_COMMENTS = "SELECT id, path, start_line, end_line, body, anchor_sha, \
        anchor_blob_oid, created_at, kind, state, sent_at, origin, anchor_content \
        FROM review_comment WHERE session_id = ?1 AND state = 'open' AND sent_at IS NULL \
        ORDER BY path, start_line, end_line, created_at, id";
    REPLIES = "SELECT r.comment_id, r.id, r.author, r.body, r.created_at \
        FROM review_comment_reply r JOIN review_comment c ON c.id = r.comment_id \
        WHERE c.session_id = ?1 ORDER BY r.created_at, r.id";
    COMMENT_PLACE = "SELECT s.repo_id, s.branch FROM review_comment c \
        JOIN review_session s ON s.id = c.session_id WHERE c.id = ?1";
    ADD_COMMENT = "INSERT INTO review_comment (id, session_id, path, start_line, end_line, \
        body, anchor_sha, anchor_blob_oid, created_at, kind, state, sent_at, origin, \
        anchor_content) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)";
    ADD_REPLY = "INSERT INTO review_comment_reply (id, comment_id, author, body, created_at) \
        VALUES (?1, ?2, ?3, ?4, ?5)";
    HAS_COMMENT = "SELECT 1 FROM review_comment WHERE id = ?1";
    HAS_REPLY = "SELECT 1 FROM review_comment_reply WHERE id = ?1";
    COMMENT_IN_SESSION = "SELECT 1 FROM review_comment WHERE id = ?1 AND session_id = ?2";
    RESOLVE_COMMENT = "UPDATE review_comment SET state = 'addressed' \
        WHERE id = ?1 AND state = 'open' AND sent_at IS NOT NULL";
    REOPEN_COMMENT = "UPDATE review_comment SET state = 'open', sent_at = NULL WHERE id = ?1";
    SET_STATE = "UPDATE review_comment SET state = ?1, \
        sent_at = CASE WHEN ?1 = 'open' THEN NULL ELSE sent_at END \
        WHERE id = ?2 AND session_id = ?3";
    EDIT_COMMENT = "UPDATE review_comment SET body = ?1, kind = ?2, sent_at = NULL \
        WHERE id = ?3 AND session_id = ?4";
    PROMOTE_COMMENT = "UPDATE review_comment SET origin = 'commit', anchor_sha = ?1, \
        anchor_blob_oid = ?2, start_line = ?3, end_line = ?4, anchor_content = NULL \
        WHERE id = ?5 AND session_id = ?6";
    MARK_SENT = "UPDATE review_comment SET sent_at = ?1 WHERE id = ?2 AND body = ?3 \
        AND session_id = ?4 AND (SELECT COUNT(*) FROM review_comment_reply \
        WHERE comment_id = review_comment.id AND author = 'user') = ?5";
    REMOVE_COMMENT = "DELETE FROM review_comment WHERE id = ?1 AND session_id = ?2";
    CLEAR_COMMENTS = "DELETE FROM review_comment WHERE session_id = ?1";

    REMOVED_RANGES = "SELECT start_line, end_line FROM review_removed WHERE session_id = ?1 \
        AND origin = ?2 AND path = ?3 AND reviewed_at = ?4 AND snapshot_key = ?5";
    ADD_REMOVED = "INSERT INTO review_removed (id, session_id, origin, path, reviewed_at, \
        reviewed_at_sha, snapshot_key, content_kind, start_line, end_line, content_bytes, \
        content, removed_at) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)";
    REMOVED = "SELECT id, origin, path, reviewed_at, reviewed_at_sha, content_kind, start_line, \
        end_line, content_bytes, content, removed_at FROM review_removed \
        WHERE session_id = ?1 AND dismissed_at IS NULL ORDER BY path, origin, start_line, id";
    DISMISS_REMOVED = "UPDATE review_removed SET dismissed_at = ?1, content = NULL, \
        content_bytes = 0 WHERE session_id = ?2 AND dismissed_at IS NULL AND id = ?3";
}

#[cfg(test)]
mod tests {
    use kira_svc_store::{steps, testkit};

    use super::*;

    /// The reads of one request, which must not scan a table.
    const HOT: &[&str] = &[
        SESSION_ID,
        FILES,
        FILE,
        RANGES,
        FILE_RANGES,
        WORKING_FILES,
        COMMENTS,
        REPLIES,
        REMOVED,
        REMOVED_RANGES,
    ];

    #[test]
    fn every_statement_prepares_and_hot_reads_use_an_index() {
        let conn = testkit::fresh(steps::REVIEW).unwrap();
        for sql in ALL {
            conn.prepare(sql).unwrap();
        }
        for sql in HOT {
            let mut plan = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let mut rows = plan.raw_query();
            while let Some(row) = rows.next().unwrap() {
                let detail: String = row.get(3).unwrap();
                // A bare alias scan walks the whole table; an indexed step says which index.
                let scans = detail.starts_with("SCAN") && !detail.contains("INDEX");
                assert!(!scans, "{sql}: {detail}");
            }
        }
    }
}
