//! Every statement on `secret_values`.

kira_svc_store::statements! {
    SECRET_PUT = "INSERT INTO secret_values (scope, owner, name, value, updated_ms) \
        VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (scope, owner, name) \
        DO UPDATE SET value = excluded.value, updated_ms = excluded.updated_ms";
    SECRET_DELETE = "DELETE FROM secret_values WHERE scope = ?1 AND owner = ?2 AND name = ?3";
    SECRET_NAMES = "SELECT name FROM secret_values WHERE scope = ?1 AND owner = ?2 ORDER BY name";
    SECRET_OWNERS = "SELECT owner, name FROM secret_values WHERE scope = ?1 ORDER BY owner, name";
    SECRET_VALUES = "SELECT name, value FROM secret_values WHERE scope = ?1 AND owner = ?2";
}
