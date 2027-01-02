//! Every statement on `code_repos`.

kira_svc_store::statements! {
    LIST = "SELECT id, name, root, repo_id, sort_order, color, created_at, hidden \
        FROM code_repos ORDER BY sort_order ASC, name ASC";
    GET = "SELECT id, name, root, repo_id, sort_order, color, created_at, hidden \
        FROM code_repos WHERE id = ?1";
    NEXT_ORDER = "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM code_repos";
    INSERT = "INSERT INTO code_repos (id, name, root, repo_id, sort_order, color, created_at, hidden) \
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)";
    RENAME = "UPDATE code_repos SET name = ?2 WHERE id = ?1";
    SET_COLOR = "UPDATE code_repos SET color = ?2 WHERE id = ?1";
    SET_HIDDEN = "UPDATE code_repos SET hidden = ?2, hidden_rev = hidden_rev + 1 WHERE id = ?1";
    IDS = "SELECT id FROM code_repos ORDER BY sort_order ASC, name ASC";
    SET_ORDER = "UPDATE code_repos SET sort_order = ?2 WHERE id = ?1";
    DELETE = "DELETE FROM code_repos WHERE id = ?1";
}

#[cfg(test)]
mod tests {
    use kira_svc_store::testkit;

    use super::ALL;

    #[test]
    fn every_statement_prepares() {
        testkit::check(ALL).expect("statements");
    }
}
