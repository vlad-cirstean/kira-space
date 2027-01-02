//! The `tabs` rows. A repository tab carries a workspace, a database tab a connection.

use std::collections::HashSet;

use kira_base::json::go_readable;
use kira_service::ServiceError;
use kira_svc_store::{Connection, Transaction, ids};
use kira_wire::Json;
use kira_wire::model::TabRecord;
use rusqlite::params;

use crate::error::internal;
use crate::{kind, sql, windows};

const ELSEWHERE: &str = "tab id belongs to another window";

/// One tab of a move; without `persist` no row is written at the target.
pub struct TabMove {
    pub record: TabRecord,
    pub persist: bool,
}

/// An unknown window is a caller's bug, not the foreign key failure a write would give.
fn check_window(conn: &Connection, key: &str) -> Result<(), ServiceError> {
    if !windows::exists(conn, key)? {
        return Err(ServiceError::contract(format!("unknown window: {key}")));
    }
    Ok(())
}

/// The tabs of a window in strip order. A row no view could draw is dropped with a warning.
pub fn list(conn: &Connection, window: &str) -> Result<Vec<TabRecord>, ServiceError> {
    check_window(conn, window)?;
    let mut statement = conn.prepare_cached(sql::TABS_OF_WINDOW)?;
    let rows = statement.query_map([window], |row| {
        // Bytes: the old app may have stored text that is not UTF-8.
        let state = go_readable(row.get_ref(4)?.as_bytes()?);
        Ok((
            TabRecord {
                id: row.get(0)?,
                connection_id: row.get(1)?,
                path: row.get(2)?,
                kind: row.get(3)?,
                state: Json::Null,
                order: row.get(5)?,
                active: row.get(6)?,
                workspace_id: row.get(7)?,
            },
            state,
        ))
    })?;
    let mut tabs = Vec::new();
    for row in rows {
        let (mut tab, state) = row?;
        match serde_json::from_str::<Json>(&state) {
            Ok(state) if state.is_object() => tab.state = state,
            _ => {
                tracing::warn!(
                    scope = "storage/tabs",
                    id = %tab.id,
                    "dropping tab row: state_json is not a JSON object"
                );
                continue;
            }
        }
        if !kind::renderable(&tab.kind) {
            tracing::warn!(
                scope = "storage/tabs",
                id = %tab.id,
                kind = %tab.kind,
                "dropping tab row: unrecognised kind"
            );
            continue;
        }
        tabs.push(tab);
    }
    Ok(tabs)
}

fn insert(
    tx: &Transaction<'_>,
    statement: &str,
    window: &str,
    tab: &TabRecord,
    order: i64,
    active: bool,
) -> Result<usize, rusqlite::Error> {
    tx.prepare_cached(statement)?.execute(params![
        tab.id,
        tab.connection_id,
        tab.path,
        tab.kind,
        tab.state.to_string(),
        order,
        active,
        tab.workspace_id,
        window,
    ])
}

fn ids_json<'a>(tabs: impl Iterator<Item = &'a TabRecord>) -> String {
    Json::from(tabs.map(|tab| tab.id.as_str()).collect::<Vec<_>>()).to_string()
}

/// Replaces the tab set of `window`: every record is checked before any write, then upserted by
/// id and the rows not named are removed. No window erases another's tabs. Gives the ids of the
/// removed tabs that closed: a row named in `private` went because its tab is kept out of storage.
pub fn save(
    tx: &Transaction<'_>,
    window: &str,
    tabs: &[TabRecord],
    private: &[String],
) -> Result<Vec<String>, ServiceError> {
    check_window(tx, window)?;
    for (at, tab) in tabs.iter().enumerate() {
        kind::validate(tab)
            .map_err(|why| ServiceError::contract(format!("repos/tabs: record {at}: {why}")))?;
    }
    for (at, tab) in (0i64..).zip(tabs) {
        let changed = insert(tx, sql::TAB_UPSERT, window, tab, at, tab.active)
            .map_err(|e| internal(&format!("repos/tabs: upsert {}", tab.id), e))?;
        if changed == 0 {
            return Err(ServiceError::contract(ELSEWHERE));
        }
    }
    let prune = |e| internal("sqlb: replace tabs: prune", e);
    let mut statement = tx.prepare_cached(sql::TABS_PRUNE).map_err(prune)?;
    let mut removed: Vec<String> = statement
        .query_map(params![window, ids_json(tabs.iter())], |row| row.get(0))
        .map_err(prune)?
        .collect::<Result<_, _>>()
        .map_err(prune)?;
    removed.retain(|id| !private.contains(id));
    Ok(removed)
}

/// The connections that tabs name.
pub fn connection_ids(conn: &Connection) -> Result<Vec<String>, rusqlite::Error> {
    ids(conn, sql::TABS_CONNECTIONS)
}

/// The id of every tab, of every window.
pub fn tab_ids(conn: &Connection) -> Result<Vec<String>, rusqlite::Error> {
    ids(conn, sql::TAB_IDS)
}

/// Drops the tabs of connections that are gone.
pub fn forget_connections(tx: &Transaction<'_>, ids: Vec<String>) -> Result<(), ServiceError> {
    tx.execute(sql::TABS_FORGET, [Json::from(ids).to_string()])?;
    Ok(())
}

/// Takes the rows of `moves` from `source` and puts the persistent ones last in `target`,
/// inactive. All or none, by the caller's transaction.
pub fn move_rows(
    tx: &Transaction<'_>,
    source: &str,
    target: &str,
    moves: &[TabMove],
) -> Result<(), ServiceError> {
    check_window(tx, source)?;
    check_window(tx, target)?;
    if moves.is_empty() {
        return Ok(());
    }
    let mut seen = HashSet::new();
    for tab in moves.iter().map(|m| &m.record) {
        kind::validate(tab)
            .map_err(|why| ServiceError::contract(format!("repos/tabs: move: {why}")))?;
        if !seen.insert(tab.id.as_str()) {
            return Err(ServiceError::contract(format!(
                "repos/tabs: tab {}: duplicate tab id: invalid tab",
                tab.id
            )));
        }
    }
    let ids = ids_json(moves.iter().map(|m| &m.record));

    let owners = |e| internal("repos/tabs: move: owners", e);
    let mut statement = tx.prepare_cached(sql::TABS_OWNERS).map_err(owners)?;
    let mut rows = statement.query([&ids]).map_err(owners)?;
    while let Some(row) = rows.next().map_err(owners)? {
        let owner: String = row.get(1).map_err(owners)?;
        if owner != source {
            return Err(ServiceError::contract(ELSEWHERE));
        }
    }
    drop(rows);

    tx.execute(sql::TABS_REMOVE, params![source, ids])
        .map_err(|e| internal("repos/tabs: move: delete", e))?;
    let next: i64 = tx
        .query_row(sql::TABS_NEXT_ORDER, [target], |row| row.get(0))
        .map_err(|e| internal("repos/tabs: move: sqlb: next sort order", e))?;
    let kept = moves.iter().filter(|m| m.persist).map(|m| &m.record);
    for (order, record) in (next..).zip(kept) {
        insert(tx, sql::TAB_INSERT, target, record, order, false)
            .map_err(|e| internal(&format!("repos/tabs: move {}: insert", record.id), e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use kira_svc_store::steps::KIRA;
    use kira_svc_store::testkit::fresh;

    use super::*;
    use crate::sql::test::{DELETES_OF, LOG_DELETES, SEED_WINDOW};

    struct Home(Connection);

    impl Home {
        fn new() -> Self {
            let home = Self(fresh(KIRA).unwrap());
            home.window("main", 0);
            home
        }

        /// `main` holds `t1` and `t2`, `other` holds `t3`.
        fn with_two_windows() -> Self {
            let mut home = Self::new();
            home.window("other", 1);
            home.save("main", &[record("t1"), record("t2")]).unwrap();
            home.save("other", &[record("t3")]).unwrap();
            home
        }

        fn window(&self, key: &str, order: i64) {
            self.0.execute(SEED_WINDOW, params![key, order]).unwrap();
        }

        fn save(&mut self, window: &str, tabs: &[TabRecord]) -> Result<(), ServiceError> {
            let tx = self.0.transaction()?;
            save(&tx, window, tabs, &[])?;
            Ok(tx.commit()?)
        }

        fn ids(&self, window: &str) -> Vec<String> {
            list(&self.0, window)
                .unwrap()
                .into_iter()
                .map(|tab| tab.id)
                .collect()
        }
    }

    fn record(id: &str) -> TabRecord {
        TabRecord {
            id: id.to_owned(),
            path: "database:app/table:t".to_owned(),
            kind: "data".to_owned(),
            state: Json::Object(Default::default()),
            ..TabRecord::default()
        }
    }

    #[test]
    fn save_rejects_invalid_records() {
        let mut home = Home::new();
        let bad = |edit: fn(&mut TabRecord)| {
            let mut tab = record("t1");
            edit(&mut tab);
            tab
        };
        let cases = [
            bad(|tab| tab.id = String::new()),
            bad(|tab| tab.path = String::new()),
            bad(|tab| tab.kind = "ddl".to_owned()),
            bad(|tab| tab.state = Json::Null),
            bad(|tab| tab.state = Json::from(vec![1, 2])),
            bad(|tab| tab.state = Json::from("x")),
        ];
        for tab in cases {
            assert!(
                home.save("main", std::slice::from_ref(&tab)).is_err(),
                "{tab:?}"
            );
        }
    }

    #[test]
    fn save_rejects_the_whole_batch_on_one_invalid_record() {
        let mut home = Home::new();
        let mut bad = record("t-bad");
        bad.kind = "not-a-real-kind".to_owned();
        let error = home.save("main", &[record("t-good"), bad]).unwrap_err();
        assert_eq!(
            error.message,
            "repos/tabs: record 1: invalid tab: model: tab \"t-bad\": unrecognised kind \
             \"not-a-real-kind\""
        );
        assert!(home.ids("main").is_empty());
    }

    #[test]
    fn save_and_list_round_trip() {
        let mut home = Home::new();
        home.save("main", &[record("t1"), record("t2")]).unwrap();
        assert_eq!(home.ids("main"), ["t1", "t2"]);
    }

    #[test]
    fn save_scopes_upsert_and_prune_by_window() {
        let mut home = Home::with_two_windows();
        assert_eq!(home.ids("main"), ["t1", "t2"]);

        home.save("main", &[record("t1")]).unwrap();
        assert_eq!(home.ids("main"), ["t1"]);
        assert_eq!(home.ids("other"), ["t3"]);

        let error = home.save("main", &[record("t3")]).unwrap_err();
        assert_eq!(error.message, ELSEWHERE);
        assert_eq!(home.ids("main"), ["t1"]);
        assert_eq!(home.ids("other"), ["t3"]);
    }

    #[test]
    fn a_tab_holding_half_an_emoji_is_kept() {
        let mut home = Home::new();
        home.save("main", &[record("t1")]).unwrap();
        home.0
            .execute_batch(r#"UPDATE tabs SET state_json = '{"text":"a\ud83d"}'"#)
            .unwrap();
        let tabs = list(&home.0, "main").unwrap();
        assert_eq!(tabs[0].state, serde_json::json!({ "text": "a\u{fffd}" }));
    }

    #[test]
    fn save_upserts_an_existing_record_in_place() {
        let mut home = Home::new();
        let mut tab = record("t1");
        tab.state = serde_json::json!({ "scrollTop": 0 });
        home.save("main", std::slice::from_ref(&tab)).unwrap();
        tab.state = serde_json::json!({ "scrollTop": 42 });
        home.save("main", std::slice::from_ref(&tab)).unwrap();
        let tabs = list(&home.0, "main").unwrap();
        assert_eq!(tabs, [tab]);
    }

    #[test]
    fn save_does_not_delete_an_unrelated_tabs_row() {
        let mut home = Home::new();
        home.0.execute_batch(LOG_DELETES).unwrap();
        home.save("main", &[record("t1"), record("t2")]).unwrap();
        let mut changed = record("t2");
        changed.state = serde_json::json!({ "edited": true });
        home.save("main", &[record("t1"), changed]).unwrap();
        let deletes: i64 = home
            .0
            .query_row(DELETES_OF, ["t1"], |row| row.get(0))
            .unwrap();
        assert_eq!(deletes, 0);
    }

    #[test]
    fn save_with_no_records_clears_the_window() {
        let mut home = Home::new();
        home.save("main", &[record("t1")]).unwrap();
        home.save("main", &[]).unwrap();
        assert!(home.ids("main").is_empty());
    }

    #[test]
    fn save_gives_what_it_removed_and_a_moved_tab_is_not_among_it() {
        let mut home = Home::with_two_windows();
        let tx = home.0.transaction().unwrap();
        let moves = [TabMove {
            record: record("t1"),
            persist: false,
        }];
        move_rows(&tx, "main", "other", &moves).unwrap();
        assert!(save(&tx, "main", &[record("t2")], &[]).unwrap().is_empty());
        assert_eq!(save(&tx, "main", &[], &[]).unwrap(), ["t2"]);
    }

    #[test]
    fn a_move_keeps_persistent_tabs_at_the_end_of_the_target() {
        let mut home = Home::with_two_windows();
        let tx = home.0.transaction().unwrap();
        let moves = [("t1", true), ("t2", false)].map(|(id, persist)| TabMove {
            record: record(id),
            persist,
        });
        move_rows(&tx, "main", "other", &moves).unwrap();
        tx.commit().unwrap();
        assert!(home.ids("main").is_empty());
        assert_eq!(home.ids("other"), ["t3", "t1"]);
    }
}
