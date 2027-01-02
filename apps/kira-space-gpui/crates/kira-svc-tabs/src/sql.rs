//! Every statement on `windows` and `tabs`.

kira_svc_store::statements! {
    WINDOW_MODE = "SELECT mode FROM windows WHERE key = ?1";
    WINDOW_SET_MODE = "UPDATE windows SET mode = ?2 WHERE key = ?1";
    WINDOW_EXISTS = "SELECT EXISTS (SELECT 1 FROM windows WHERE key = ?1)";
    WINDOW_INSERT = "INSERT INTO windows (key, sort_order, bounds_json) VALUES (?1, ?2, ?3)";
    WINDOWS_ALL = "SELECT key, sort_order, bounds_json FROM windows ORDER BY sort_order ASC";
    WINDOWS_REVIEW = "SELECT window_key FROM ade_review_windows";
    WINDOW_DELETE = "DELETE FROM windows WHERE key = ?1";
    WINDOW_NEXT_ORDER = "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM windows";
    WINDOW_SET_BOUNDS = "UPDATE windows SET bounds_json = ?2 WHERE key = ?1";

    TABS_OF_WINDOW = "SELECT id, connection_id, path, kind, state_json, sort_order, active, workspace_id \
        FROM tabs WHERE window_key = ?1 ORDER BY sort_order ASC";
    // No row changed: the id belongs to another window's row, which the WHERE leaves alone.
    TAB_UPSERT = "INSERT INTO tabs \
        (id, connection_id, path, kind, state_json, sort_order, active, workspace_id, window_key) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
        ON CONFLICT(id) DO UPDATE SET connection_id = excluded.connection_id, path = excluded.path, \
        kind = excluded.kind, state_json = excluded.state_json, sort_order = excluded.sort_order, \
        active = excluded.active, workspace_id = excluded.workspace_id \
        WHERE tabs.window_key = excluded.window_key";
    TAB_INSERT = "INSERT INTO tabs \
        (id, connection_id, path, kind, state_json, sort_order, active, workspace_id, window_key) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)";
    TABS_PRUNE = "DELETE FROM tabs WHERE window_key = ?1 AND id NOT IN (SELECT value FROM json_each(?2)) RETURNING id";
    TABS_OWNERS = "SELECT id, window_key FROM tabs WHERE id IN (SELECT value FROM json_each(?1))";
    TABS_REMOVE = "DELETE FROM tabs WHERE window_key = ?1 AND id IN (SELECT value FROM json_each(?2))";
    TABS_FORGET = "DELETE FROM tabs WHERE connection_id IN (SELECT value FROM json_each(?1))";
    TABS_CONNECTIONS = "SELECT DISTINCT connection_id FROM tabs WHERE connection_id IS NOT NULL";
    TAB_IDS = "SELECT id FROM tabs";
    TABS_NEXT_ORDER = "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM tabs WHERE window_key = ?1";
}

#[cfg(test)]
pub(crate) mod test {
    pub(crate) const SEED_WINDOW: &str = "INSERT INTO windows (key, sort_order) VALUES (?1, ?2)";
    pub(crate) const LOG_DELETES: &str = "CREATE TABLE test_deleted_tab_ids (id TEXT NOT NULL); \
        CREATE TRIGGER test_log_tab_delete AFTER DELETE ON tabs \
        BEGIN INSERT INTO test_deleted_tab_ids (id) VALUES (old.id); END";
    pub(crate) const DELETES_OF: &str = "SELECT COUNT(*) FROM test_deleted_tab_ids WHERE id = ?1";
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_statements_of_this_crate_prepare() {
        kira_svc_store::testkit::check(super::ALL).unwrap();
    }
}
