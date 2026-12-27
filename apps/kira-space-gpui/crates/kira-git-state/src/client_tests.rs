//! Refcounted holds: one open and one close per path, in turn, and a failed open tried again.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::TestAppContext;
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_backend::message::WireError;
use kira_wire::{Empty, gitclient};

use super::*;

fn methods(fake: &Fake) -> Vec<String> {
    fake.calls().into_iter().map(|call| call.method).collect()
}

fn opened(repo_id: &str) -> gitrpc::RepoOpenResult {
    gitrpc::RepoOpenResult {
        kind: "ok".into(),
        repo: Some(gitclient::RepoSummary {
            repo_id: repo_id.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[gpui::test]
async fn holds_of_one_path_share_an_open_and_close_once(cx: &mut TestAppContext) {
    let fake = Fake::new();
    let backend: Arc<dyn Backend> = fake.clone();
    cx.update(|cx| client::install(backend, cx));
    let refuse = Arc::new(AtomicBool::new(true));
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.on(bridge::GIT_SERVICE_REPO_CLOSE, |_| Ok(Empty::default()));
    let refusing = refuse.clone();
    fake.on(bridge::GIT_SERVICE_REPO_OPEN, move |_| {
        if refusing.swap(false, Ordering::SeqCst) {
            return Err(WireError {
                code: "E_INTERNAL".into(),
                message: "refused".into(),
                details: None,
            });
        }
        Ok(opened("r1"))
    });
    let window = cx.update(|cx| GitWindow::of("w1", cx));
    let take = |cx: &mut TestAppContext| window.update(cx, |w, cx| w.hold("/r", cx));

    let failed = take(cx);
    cx.run_until_parked();
    assert!(matches!(failed.peek(), Some(Err(_))));

    let (first, second) = (take(cx), take(cx));
    cx.run_until_parked();
    drop(failed);
    assert!(window.read_with(cx, |w, _| w.holds_repo("r1")));
    assert_eq!(
        methods(&fake),
        [
            "GitService.ResetWindow",
            "GitService.RepoOpen",
            "GitService.RepoOpen"
        ]
    );
    drop(first);
    cx.run_until_parked();
    assert_eq!(methods(&fake).len(), 3, "one holder is left");
    drop(second);
    let again = take(cx);
    cx.run_until_parked();
    assert_eq!(
        methods(&fake).len(),
        3,
        "a hold taken before the release ran keeps it open"
    );
    drop(again);
    cx.run_until_parked();
    assert_eq!(methods(&fake)[3..], ["GitService.RepoClose"]);
    assert!(!window.read_with(cx, |w, _| w.holds_repo("r1")));
}
