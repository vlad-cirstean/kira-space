//! Every statement of the log.

kira_svc_store::statements! {
    UPSERT = "INSERT INTO op_log (id, started_ms, duration_ms, category, kind, status, module, \
        trigger_, source, subject, repo_root, repo_name, task_id, parent_id, command, error, \
        steps_json, steps_dropped, background, repeat_count, connection_id, tab_id, rows, \
        command_truncated, path) \
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
        ON CONFLICT (id) DO UPDATE SET duration_ms = excluded.duration_ms, \
        status = excluded.status, source = excluded.source, subject = excluded.subject, \
        command = excluded.command, error = excluded.error, steps_json = excluded.steps_json, \
        steps_dropped = excluded.steps_dropped, repeat_count = excluded.repeat_count, \
        rows = excluded.rows, command_truncated = excluded.command_truncated, \
        path = excluded.path";
    RECENT = "SELECT id, started_ms, duration_ms, category, kind, status, module, trigger_, \
        source, subject, repo_root, repo_name, task_id, parent_id, command, error, steps_json, \
        steps_dropped, background, repeat_count, connection_id, tab_id, rows, \
        command_truncated, path FROM op_log ORDER BY started_ms DESC, id DESC LIMIT ?";
    PRUNE_AGE_OTHER = "DELETE FROM op_log WHERE category <> ? AND started_ms < ?";
    PRUNE_AGE_CATEGORY = "DELETE FROM op_log WHERE category = ? AND started_ms < ?";
    PRUNE_COUNT_OTHER = "DELETE FROM op_log WHERE id IN (SELECT id FROM op_log \
        WHERE category <> ? ORDER BY started_ms DESC, id DESC LIMIT -1 OFFSET ?)";
    PRUNE_COUNT_CATEGORY = "DELETE FROM op_log WHERE id IN (SELECT id FROM op_log \
        WHERE category = ? ORDER BY started_ms DESC, id DESC LIMIT -1 OFFSET ?)";
    RECONCILE = "UPDATE op_log SET status = 'error', error = ? WHERE status = 'running'";
    CONNECTIONS = "SELECT DISTINCT connection_id FROM op_log WHERE connection_id IS NOT NULL";
    FORGET_CONNECTIONS = "UPDATE op_log SET connection_id = NULL \
        WHERE connection_id IN (SELECT value FROM json_each(?))";
}
