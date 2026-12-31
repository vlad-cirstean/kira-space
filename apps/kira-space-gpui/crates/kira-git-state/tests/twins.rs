//! The review thread word over the case file the phone's TypeScript reads too; its half is
//! `apps/kira-space/tests/twins/twins.spec.ts`.

use kira_git_state::review_comments::CommentState;
use kira_wire::gitsession::CommentEntry;
use serde_json::{Value, json};

#[test]
fn review_thread_state() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../../../kira-space/tests/twins/cases.json"
    ))
    .unwrap_or_default();
    let cases = cases["threadState"].as_array().cloned().unwrap_or_default();
    assert!(!cases.is_empty());
    for case in cases {
        let mut entry = json!(CommentEntry::default());
        for (key, value) in case["comment"].as_object().into_iter().flatten() {
            entry[key] = value.clone();
        }
        let state = CommentState::of(&serde_json::from_value(entry).unwrap_or_default());
        assert_eq!(
            format!("{state:?}").to_lowercase(),
            case["state"].as_str().unwrap_or_default(),
            "{case}"
        );
    }
}
