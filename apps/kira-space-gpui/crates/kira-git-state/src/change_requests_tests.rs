use std::sync::Arc;

use gpui::{AppContext as _, TestAppContext};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_query::{client, hub};
use kira_wire::{Empty, bridge};

use super::*;
use crate::store::{CommitRecord, DecorationRef};

fn sha(n: u8) -> String {
    format!("{n:02x}").repeat(20)
}

/// A straight history: row 0 is the newest, `main` marks row 3.
fn store() -> CommitStore {
    let mut store = CommitStore::default();
    let records: Vec<CommitRecord> = (0..5)
        .map(|n| CommitRecord {
            sha: sha(n + 1),
            parents: (n < 4).then(|| sha(n + 2)).into_iter().collect(),
            decoration: (n == 3)
                .then(|| DecorationRef::Branch {
                    name: "refs/heads/main".into(),
                    is_head: false,
                })
                .into_iter()
                .collect(),
            ..CommitRecord::default()
        })
        .collect();
    store.append_records(&records);
    store
}

fn record(number: i64, head: u8) -> ChangeRequestRecord {
    ChangeRequestRecord {
        number,
        head_sha: sha(head),
        base_ref: "main".into(),
        ..ChangeRequestRecord::default()
    }
}

#[test]
fn ancestry_stops_at_the_base_and_the_first_branch_wins() {
    let by_branch = vec![
        ("a".to_owned(), record(1, 1)),
        ("b".to_owned(), record(2, 2)),
    ];
    let tagged = ancestry(&by_branch, &store(), 100);
    assert_eq!(tagged[&sha(1)].number, 1);
    assert_eq!(tagged[&sha(2)].number, 2, "its own tip");
    assert_eq!(tagged[&sha(3)].number, 2, "reached through the second tip");
    assert!(!tagged.contains_key(&sha(4)), "behind the base");
    assert!(ancestry(&vec![("x".into(), record(9, 99))], &store(), 100).is_empty());
    // The budget is shared with the walk of the base, which takes two.
    assert_eq!(ancestry(&by_branch, &store(), 3).len(), 1);
}

fn start(cx: &mut TestAppContext) -> (Arc<Fake>, Entity<ChangeRequests>) {
    let fake = Fake::new();
    let backend: Arc<dyn Backend> = fake.clone();
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.on(bridge::GIT_SERVICE_GIT_HOST_INFO, |_| {
        Ok(gitrpc::GitHostInfoResult::default())
    });
    fake.on(bridge::GIT_SERVICE_BRANCH_CHANGE_REQUEST_INDEX, |_| {
        Ok(gitrpc::BranchChangeRequestIndexResult::default())
    });
    let state = cx.update(|cx| {
        client::install(backend.clone(), cx);
        hub::install(backend.events(), cx);
        let window = GitWindow::of("w1", cx);
        let state = cx.new(|cx| ChangeRequests::new(window, cx));
        state.update(cx, |s, cx| s.set_repo_id(Some("/r".into()), cx));
        state
    });
    cx.run_until_parked();
    (fake, state)
}

fn calls(fake: &Fake, method: &str) -> usize {
    fake.calls().iter().filter(|c| c.method == method).count()
}

#[gpui::test]
async fn only_the_resting_selection_is_looked_up_and_disabled_sticks(cx: &mut TestAppContext) {
    let (fake, state) = start(cx);
    let commit = "GitService.CommitResolveChangeRequests";
    fake.on(bridge::GIT_SERVICE_COMMIT_RESOLVE_CHANGE_REQUESTS, |_| {
        Ok(ChangeRequestLookup {
            kind: "disabled".into(),
            ..ChangeRequestLookup::default()
        })
    });
    for n in 1..4 {
        state.update(cx, |s, cx| s.select(Some(sha(n)), cx));
    }
    assert_eq!(calls(&fake, commit), 0);
    cx.executor().advance_clock(SELECT_DELAY);
    cx.run_until_parked();
    assert_eq!(calls(&fake, commit), 1);
    state.update(cx, |s, cx| {
        s.select(Some(sha(4)), cx);
        s.resolve_branch("feature", cx);
    });
    cx.executor().advance_clock(SELECT_DELAY);
    cx.run_until_parked();
    assert_eq!(calls(&fake, commit), 1);
    assert_eq!(calls(&fake, "GitService.BranchResolveChangeRequest"), 0);
}

#[gpui::test]
async fn branch_lookups_are_bounded_and_not_repeated(cx: &mut TestAppContext) {
    let (fake, state) = start(cx);
    let branch = "GitService.BranchResolveChangeRequest";
    fake.hold(bridge::GIT_SERVICE_BRANCH_RESOLVE_CHANGE_REQUEST);
    let names: Vec<String> = (0..10).map(|n| format!("b{n}")).collect();
    state.update(cx, |s, cx| {
        s.ensure_snapshot(&names, cx);
        s.resolve_branch("b0", cx);
    });
    cx.run_until_parked();
    assert_eq!(calls(&fake, branch), CONCURRENCY);
}
