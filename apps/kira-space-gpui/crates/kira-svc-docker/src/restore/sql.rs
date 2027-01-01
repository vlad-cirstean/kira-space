//! Every statement on `docker_restore_engines` and `docker_restore_containers`.

kira_svc_store::statements! {
    ENGINE_LOAD = "SELECT context, host, boot_id, boot_at, state, detected_at, updated_at \
        FROM docker_restore_engines WHERE engine_id = ?1";
    ENGINE_SAVE = "INSERT INTO docker_restore_engines \
        (engine_id, context, host, boot_id, boot_at, state, detected_at, updated_at) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
        ON CONFLICT (engine_id) DO UPDATE SET context = excluded.context, host = excluded.host, \
        boot_id = excluded.boot_id, boot_at = excluded.boot_at, state = excluded.state, \
        detected_at = excluded.detected_at, updated_at = excluded.updated_at";
    ENTRIES_LOAD = "SELECT container_id, name, image, compose_project, compose_service, \
        compose_depends_on, restart_policy, added_at, stopped_seen_at \
        FROM docker_restore_containers WHERE engine_id = ?1 ORDER BY name, container_id";
    ENTRIES_DELETE = "DELETE FROM docker_restore_containers WHERE engine_id = ?1";
    ENTRY_INSERT = "INSERT INTO docker_restore_containers (engine_id, container_id, name, image, \
        compose_project, compose_service, compose_depends_on, restart_policy, added_at, \
        stopped_seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)";
    // Its containers go with it, by the foreign key.
    PRUNE = "DELETE FROM docker_restore_engines WHERE updated_at < ?1";
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_statements_of_this_crate_prepare() {
        kira_svc_store::testkit::check(super::ALL).unwrap();
    }
}
