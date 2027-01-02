//! Every statement on `runner_grants`. Kind `db` belongs to the database agent server.

kira_svc_store::statements! {
    GRANT_PUT = "INSERT INTO runner_grants (session_id, kind, token_hash, salt, grant_json) \
        VALUES (?1, 'agent', ?2, ?3, ?4) ON CONFLICT (session_id, kind, token_hash) \
        DO UPDATE SET salt = excluded.salt, grant_json = excluded.grant_json";
    GRANT_DELETE = "DELETE FROM runner_grants \
        WHERE session_id = ?1 AND kind = 'agent' AND token_hash = ?2";
    GRANT_LIST = "SELECT session_id, token_hash, salt, grant_json FROM runner_grants \
        WHERE kind = 'agent' AND (?1 IS NULL OR session_id = ?1) ORDER BY rowid";
}
