//! A search from its start to its last event, as a window sees it.

#![cfg(test)]

use std::path::Path;
use std::sync::Arc;

use kira_file_search::Query;
use kira_service::testkit::start;
use kira_svc_gitclient::UserRunner;
use kira_svc_workspace::{Session, start_search};
use kira_wire::bridge::CodeSearchEvent;

use futures_util as _;
use kira_base as _;
use kira_files as _;
use kira_git_porcelain as _;
use kira_messages as _;
use kira_svc_oplog as _;
use kira_svc_settings as _;
use kira_svc_store as _;
use nix as _;
use rusqlite as _;
use tokio as _;
use tokio_util as _;
use tracing as _;

fn query(text: &str, regex: bool) -> Query {
    Query {
        query: text.to_owned(),
        regex,
        ..Query::default()
    }
}

#[test]
fn hits_cancel_and_a_wrong_pattern() {
    let (backend, ctx) = start(Vec::new()).expect("backend");
    let events = backend.events();
    let dir = tempfile::tempdir().expect("folder");
    std::fs::write(dir.path().join("a.txt"), "one needle\n").expect("seed");
    let session = Arc::new(Session::new(
        "r1",
        dir.path(),
        Path::new("git"),
        Arc::new(UserRunner::new()),
    ));

    let refused = start_search(&ctx, session.clone(), "main", query("(", true));
    assert_eq!(refused.expect_err("pattern").code, "E_BAD_REQUEST");

    let until_done = |id: &str| {
        let mut all = Vec::new();
        loop {
            let event = events.recv_blocking().expect("an event");
            let payload: CodeSearchEvent = serde_json::from_value(event.payload).expect("payload");
            assert_eq!(event.window.as_deref(), Some("main"));
            if payload.search_id != id {
                continue;
            }
            let done = payload.done;
            all.push(payload);
            if done {
                return all;
            }
        }
    };

    let handle =
        start_search(&ctx, session.clone(), "main", query("needle", false)).expect("start");
    let got = until_done(&handle.search_id);
    let paths: Vec<_> = got
        .iter()
        .flat_map(|event| &event.files)
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, ["a.txt"]);
    let last = got.last().expect("done");
    assert_eq!(last.stats.as_ref().expect("stats").matches, 1);
    assert_eq!(last.error, None);

    let handle =
        start_search(&ctx, session.clone(), "main", query("needle", false)).expect("start");
    session.cancel_search();
    let got = until_done(&handle.search_id);
    assert_eq!(got.last().expect("done").error, None);
}
