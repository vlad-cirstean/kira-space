//! The rules the phone's TypeScript and this crate both hold, over one case file. The TypeScript
//! half is `apps/kira-space/tests/twins/twins.spec.ts`.

use std::collections::HashMap;

use kira_ade_state::activity::{HookState, activity_kind, with_tui_activity};
use kira_ade_state::board::fold::{FoldRow, fold_rows, keep_shown};
use kira_ade_state::board::graph::BranchGraph;
use kira_ade_state::board::shelf::{Shelf, shelf_ids, shelve};
use kira_ade_state::board::tags::{TagInput, branch_tag};
use kira_ade_state::sessions::{SessionName, session_title};
use kira_ade_state::task_sessions::{TaskSessionState, last_said_of, task_sessions_of};
use kira_wire::adewire::{Board, Branch, Plan, Session, Task};
use serde_json::{Value, json};

fn cases() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../kira-space/tests/twins/cases.json"
    );
    let read = std::fs::read_to_string(path).map_err(|error| error.to_string());
    match read.and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string())) {
        Ok(cases) => cases,
        Err(error) => panic!("{path}: {error}"),
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// The default of a wire type with the fields `over` states.
macro_rules! filled {
    ($kind:ty, $over:expr) => {{
        let mut base = serde_json::to_value(<$kind>::default()).unwrap();
        for (key, value) in $over.as_object().unwrap() {
            base[key] = value.clone();
        }
        serde_json::from_value::<$kind>(base).unwrap()
    }};
}

#[test]
fn session_state() {
    for case in list(&cases()["activity"]) {
        let session = filled!(Session, case["session"]);
        assert_eq!(
            activity_kind(&session).name(),
            text(&case["kind"]),
            "{case}"
        );
    }
}

#[test]
fn branch_fold() {
    let cases = cases();
    for case in list(&cases["fold"]) {
        let rows: Vec<FoldRow> = list(&case["rows"])
            .iter()
            .map(|r| FoldRow {
                id: text(&r["id"]).to_string(),
                depth: r["depth"].as_u64().unwrap() as usize,
                temp: r["temp"].as_bool().unwrap(),
                keep: r["keep"].as_bool().unwrap(),
            })
            .collect();
        let fold = fold_rows(&rows, case["cap"].as_u64().unwrap() as usize);
        let mut shown: Vec<&String> = fold.shown.iter().collect();
        shown.sort();
        assert_eq!(json!(shown), case["shown"], "{case}");
        assert_eq!(json!(fold.hidden), case["hidden"], "{case}");
    }
    for case in list(&cases["keepShown"]) {
        let branch = filled!(Branch, case["branch"]);
        let keep = keep_shown(
            &branch,
            case["hasPr"].as_bool().unwrap(),
            case["sessionLive"].as_bool().unwrap(),
        );
        assert_eq!(json!(keep), case["keep"], "{case}");
    }
}

#[test]
fn branch_tags() {
    for case in list(&cases()["branchTags"]) {
        let task = filled!(Task, json!({ "id": "t", "branchIds": ["x"] }));
        let board = Board {
            tasks: vec![task],
            branches: vec![filled!(Branch, case["branch"])],
            ..Board::default()
        };
        let graph = BranchGraph::new(&board);
        let tag = branch_tag(&TagInput {
            branch: &board.branches[0],
            graph: &graph,
            unpushed: case["unpushed"].as_bool().unwrap(),
            after: &HashMap::new(),
            main_name: "main",
        });
        assert_eq!(tag.kind(), text(&case["kind"]), "{case}");
        assert_eq!(tag.tone().name(), text(&case["tone"]), "{case}");
    }
}

#[test]
fn session_titles() {
    for case in list(&cases()["sessionTitles"]) {
        let sessions: Vec<Session> = list(&case["sessions"])
            .iter()
            .map(|s| filled!(Session, s))
            .collect();
        for (session, want) in sessions.iter().zip(list(&case["titles"])) {
            let title = session_title(session, &sessions);
            let name = match title.name {
                SessionName::Orchestrator => None,
                SessionName::Named(name) => Some(name),
            };
            assert_eq!(json!([name, title.nth]), *want, "{case}");
        }
    }
}

#[test]
fn task_sessions() {
    for case in list(&cases()["taskSessions"]) {
        let sessions: Vec<Session> = list(&case["sessions"])
            .iter()
            .map(|s| filled!(Session, s))
            .collect();
        let got = task_sessions_of(&sessions);
        let state = match got.state {
            TaskSessionState::Input => "input",
            TaskSessionState::Running => "running",
            TaskSessionState::Unseen => "unseen",
            TaskSessionState::Open => "open",
            TaskSessionState::None => "none",
        };
        assert_eq!(state, text(&case["state"]), "{case}");
        assert_eq!(json!(got.count), case["count"], "{case}");
        let said = last_said_of(&sessions).map(|s| s.id.as_str());
        assert_eq!(said, case["lastSaid"].as_str(), "{case}");
    }
}

fn shelf_named(name: &str) -> Shelf {
    match name {
        "later" => Shelf::Later,
        "backlog" => Shelf::Backlog,
        _ => Shelf::Plan,
    }
}

#[test]
fn shelves() {
    let cases = cases();
    let first = &cases["shelves"][0];
    let board = Board {
        tasks: list(&first["tasks"])
            .iter()
            .map(|id| filled!(Task, json!({ "id": id })))
            .collect(),
        plan: filled!(Plan, first["plan"]),
        ..Board::default()
    };
    for name in ["plan", "later", "backlog"] {
        let got = shelf_ids(&board, shelf_named(name));
        assert_eq!(json!(got), first["shelves"][name], "{name}");
    }
    for case in list(&cases["shelve"]) {
        let mut moved = board.clone();
        let before = Some(text(&case["beforeId"])).filter(|id| !id.is_empty());
        let shelf = shelf_named(text(&case["shelf"]));
        shelve(&mut moved, text(&case["taskId"]), shelf, before);
        assert_eq!(json!(moved.plan.order), case["order"], "{case}");
        assert_eq!(json!(moved.plan.day), case["day"], "{case}");
        assert_eq!(json!(moved.plan.backlog), case["backlog"], "{case}");
    }
}

#[test]
fn terminal_activity() {
    for case in list(&cases()["tuiActivity"]) {
        let mut session = filled!(Session, case["session"]);
        let hook = case["hook"].as_object().map(|hook| HookState {
            phase: text(&hook["phase"]).to_string(),
            background: hook["background"].as_i64().unwrap(),
            at: hook["at"].as_i64(),
        });
        with_tui_activity(&mut session, hook.as_ref());
        assert_eq!(session.activity, text(&case["activity"]), "{case}");
        assert_eq!(
            json!(session.last_active_at),
            case["lastActiveAt"],
            "{case}"
        );
    }
}
