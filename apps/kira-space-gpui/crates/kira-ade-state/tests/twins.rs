//! The rules the phone's TypeScript and this crate both hold, over one case file. The TypeScript
//! half is `apps/kira-space/tests/twins/twins.spec.ts`.

use std::collections::{HashMap, HashSet};

use kira_ade_state::activity::activity_kind;
use kira_ade_state::board::fold::{FoldRow, fold_rows, keep_shown};
use kira_ade_state::board::needs::{NeedsInput, needs_you};
use kira_wire::adewire::{Board, Branch, ChangeRequest, Session, Task};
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
fn waits_and_their_labels() {
    let cases = cases();
    for case in list(&cases["needsYou"]) {
        let board = Board {
            tasks: list(&case["tasks"])
                .iter()
                .map(|t| filled!(Task, t))
                .collect(),
            branches: list(&case["branches"])
                .iter()
                .map(|b| filled!(Branch, b))
                .collect(),
            unattached: serde_json::from_value(case["unattached"].clone()).unwrap(),
            ..Board::default()
        };
        let sessions: Vec<Session> = list(&case["sessions"])
            .iter()
            .map(|s| filled!(Session, s))
            .collect();
        let change_requests: HashMap<String, ChangeRequest> = case["changeRequests"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(id, request)| (id.clone(), filled!(ChangeRequest, request)))
            .collect();
        let approval_tasks: HashSet<String> = list(&case["approvalTaskIds"])
            .iter()
            .map(|id| text(id).to_string())
            .collect();
        let items = needs_you(&NeedsInput {
            board: &board,
            sessions: &sessions,
            change_requests: &change_requests,
            approval_tasks: &approval_tasks,
            now_ms: case["nowMs"].as_i64().unwrap(),
        });
        let got: Vec<Value> = items
            .iter()
            .map(|i| {
                json!({
                    "id": i.id,
                    "action": i.kind.action().name(),
                    "branchId": i.branch_id,
                    "sessionId": i.session_id,
                    "ageMs": i.age_ms,
                })
            })
            .collect();
        assert_eq!(json!(got), case["expect"], "{case}");
        for item in &items {
            let key = &cases["waitKinds"][item.kind.name()];
            assert_eq!(item.kind.label_key(), text(key));
        }
    }
}
