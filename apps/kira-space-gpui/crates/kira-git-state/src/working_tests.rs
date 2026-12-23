use std::sync::Arc;

use gpui::{AppContext as _, TestAppContext};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_backend::message::WireError;
use kira_query::client;
use kira_wire::{Empty, bridge};

use super::*;

#[gpui::test]
async fn files_follow_the_selection(cx: &mut TestAppContext) {
    let fake = Fake::new();
    let backend: Arc<dyn Backend> = fake.clone();
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.on(bridge::GIT_SERVICE_WORKING_DETAIL, |_| {
        Ok(gitrpc::WorkingDetailResult {
            files: vec![FileChange::default()],
            ..Default::default()
        })
    });
    let working = cx.update(|cx| {
        client::install(backend, cx);
        let window = GitWindow::of("w1", cx);
        cx.new(|_| {
            let mut working = Working::new(window);
            working.set_repo_id(Some("/r".into()));
            working
        })
    });
    let reads = |fake: &Fake| {
        let calls = fake.calls();
        calls
            .iter()
            .filter(|c| c.method == "GitService.WorkingDetail")
            .count()
    };
    let files = |cx: &mut TestAppContext| working.read_with(cx, |w, _| w.files().len());

    working.update(cx, |w, cx| w.refresh(cx));
    cx.run_until_parked();
    assert_eq!(reads(&fake), 0, "nothing selected");
    working.update(cx, |w, cx| w.select(true, cx));
    cx.run_until_parked();
    assert_eq!(files(cx), 1);
    working.update(cx, |w, cx| w.select(false, cx));
    assert_eq!(files(cx), 0);
    working.update(cx, |w, cx| w.select(true, cx));
    cx.run_until_parked();
    assert_eq!((reads(&fake), files(cx)), (2, 1));

    fake.on(bridge::GIT_SERVICE_WORKING_DETAIL, |_| {
        Err::<gitrpc::WorkingDetailResult, _>(WireError {
            code: "E_GIT".into(),
            message: "boom".into(),
            details: None,
        })
    });
    working.update(cx, |w, cx| w.select(true, cx));
    cx.run_until_parked();
    assert_eq!(files(cx), 0);
    assert!(working.read_with(cx, |w, _| w.error().is_some_and(|e| e.contains("boom"))));
}
