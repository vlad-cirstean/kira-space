kira_svc_store::statements! {
    STATES = "SELECT id, sort_order, created_at, updated_at, schedule_task_id, schedule_branch_id \
        FROM scripts";
    COLLECTIONS = "SELECT name, sort_order FROM script_collections ORDER BY sort_order ASC, name ASC";
    COLLECTIONS_PRUNE = "DELETE FROM script_collections WHERE name NOT IN \
        (SELECT collection FROM scripts)";
    COLLECTION_RENAME = "UPDATE script_collections SET name = ?2 WHERE name = ?1";
    COLLECTION_ADD = "INSERT OR IGNORE INTO script_collections (name, sort_order) \
        VALUES (?1, (SELECT COALESCE(MAX(sort_order), -1) + 1 FROM script_collections))";
    SET_NAMES = "SELECT name FROM script_collections ORDER BY sort_order ASC, name ASC";
    SET_NAME_ORDER = "UPDATE script_collections SET sort_order = ?2 WHERE name = ?1";
    SET_IDS = "SELECT id FROM scripts WHERE collection = ?1 ORDER BY sort_order ASC, name ASC";
    SET_ID_ORDER = "UPDATE scripts SET sort_order = ?2 WHERE id = ?1";
    SET_TARGET = "UPDATE scripts SET schedule_task_id = ?2, schedule_branch_id = ?3 WHERE id = ?1";
    LAST_GOOD = "SELECT id, config_json FROM scripts WHERE config_json <> ''";
    NEXT_ORDER = "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM scripts WHERE collection = ?1";
    RECORD = "INSERT INTO scripts (id, name, command, working_dir, dir_mode, color, collection, \
        sort_order, created_at, updated_at, kind, params_json, smart_json, use_ade_dir, \
        schedule_json, config_json) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10, ?11, ?12, ?13, ?14, ?15) \
        ON CONFLICT (id) DO UPDATE SET name = excluded.name, command = excluded.command, \
        working_dir = excluded.working_dir, dir_mode = excluded.dir_mode, \
        color = excluded.color, collection = excluded.collection, \
        updated_at = excluded.updated_at, kind = excluded.kind, \
        params_json = excluded.params_json, smart_json = excluded.smart_json, \
        use_ade_dir = excluded.use_ade_dir, schedule_json = excluded.schedule_json, \
        config_json = excluded.config_json";
    FORGET = "DELETE FROM scripts WHERE id = ?1";
}

#[cfg(test)]
mod tests {
    #[test]
    fn statements_prepare() {
        kira_svc_store::testkit::check(super::ALL).unwrap();
    }
}
