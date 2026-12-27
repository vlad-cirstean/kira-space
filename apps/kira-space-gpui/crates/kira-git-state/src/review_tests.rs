use std::sync::Arc;

use gpui::{AppContext as _, Entity, TestAppContext};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_query::hub;
use kira_wire::{Empty, bridge};
use serde_json::json;

use crate::client::GitWindow;
use crate::review::{Pane, Review};
use crate::review_files::{ReviewFiles, Target};

fn window(cx: &mut TestAppContext) -> (Arc<Fake>, Entity<GitWindow>) {
    let fake = Fake::new();
    let backend: Arc<dyn Backend> = fake.clone();
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.answer_later();
    let window = cx.update(|cx| {
        kira_core::clock::Clock::install_system(cx);
        kira_query::client::install(backend.clone(), cx);
        hub::install(backend.events(), cx);
        GitWindow::of("w1", cx)
    });
    cx.run_until_parked();
    (fake, window)
}

fn resolution(base: &str, commits: i64) -> serde_json::Value {
    json!({
        "branch": "topic",
        "base": base,
        "reason": "override",
        "range": { "kind": "ask", "commitCount": commits },
        "candidates": [],
    })
}

#[gpui::test]
fn a_slow_recheck_never_reverts_a_newer_base(cx: &mut TestAppContext) {
    let (fake, window) = window(cx);
    let review = cx.new(|cx| Review::new(window, false, cx));
    review.update(cx, |r, cx| {
        r.set_target("/r".into(), "topic".into(), None, Pane::Commits, cx);
    });
    cx.run_until_parked();
    assert!(fake.answer(fake.take_calls()[0].id, Ok(resolution("main", 1))));
    cx.run_until_parked();

    review.update(cx, |r, cx| r.check_now(cx));
    cx.run_until_parked();
    let recheck = fake.take_calls()[0].id;
    review.update(cx, |r, cx| r.set_base("develop".into(), cx));
    cx.run_until_parked();
    assert!(fake.answer(fake.take_calls()[0].id, Ok(resolution("develop", 1))));
    cx.run_until_parked();
    fake.answer(recheck, Ok(resolution("main", 2)));
    cx.run_until_parked();

    review.read_with(cx, |r, _| {
        assert_eq!(
            r.resolution().and_then(|r| r.base.as_deref()),
            Some("develop")
        );
        assert!(!r.stale());
    });
}

#[gpui::test]
fn marks_are_sent_in_order_and_a_failure_is_kept(cx: &mut TestAppContext) {
    let (fake, window) = window(cx);
    let files = cx.new(|cx| ReviewFiles::new(window, cx));
    let target = Target {
        repo_id: "/r".into(),
        branch: "topic".into(),
        base: "main".into(),
    };
    files.update(cx, |f, cx| f.set_target(Some(target.clone()), cx));
    cx.run_until_parked();
    fake.take_calls();

    files.update(cx, |f, cx| {
        f.mark("a".into(), true, None, cx);
        f.mark("a".into(), true, None, cx);
        f.mark("b".into(), true, None, cx);
    });
    cx.run_until_parked();
    let first = fake.take_calls();
    assert_eq!(first.len(), 1);
    fake.answer(
        first[0].id,
        Err(kira_backend::message::WireError {
            code: "E".into(),
            message: "disk full".into(),
            details: None,
        }),
    );
    cx.run_until_parked();
    let second = fake.take_calls();
    assert_eq!(second.len(), 1);
    files.read_with(cx, |f, _| assert!(f.pending()));
    fake.answer(
        second[0].id,
        Ok(json!({ "review": { "kind": "full", "changedSinceReview": false } })),
    );
    cx.run_until_parked();
    files.read_with(cx, |f, _| {
        assert!(!f.pending());
        assert_eq!(f.mark_error(), None);
    });

    // A new target forgets the waiting marks.
    files.update(cx, |f, cx| f.mark("c".into(), true, None, cx));
    cx.run_until_parked();
    files.update(cx, |f, cx| f.set_target(Some(target), cx));
    files.read_with(cx, |f, _| assert!(!f.pending()));
}
