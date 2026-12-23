use std::sync::Arc;

use gpui::{AppContext as _, TestAppContext};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_query::{client, hub};
use kira_wire::{Empty, bridge, gitclient, gitsession};
use serde_json::json;

use super::*;

fn head(name: &str) -> gitsession::RefsResult {
    gitsession::RefsResult {
        head: gitclient::HeadState {
            kind: "branch".into(),
            name: name.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[gpui::test]
fn an_older_reply_answered_last_is_dropped(cx: &mut TestAppContext) {
    let fake = Fake::new();
    let backend: Arc<dyn Backend> = fake.clone();
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.answer_later();
    let refs = cx.update(|cx| {
        client::install(backend.clone(), cx);
        hub::install(backend.events(), cx);
        let window = GitWindow::of("w1", cx);
        cx.new(|cx| Refs::new(window, cx))
    });
    let branch =
        |cx: &TestAppContext| refs.read_with(cx, |r, _| r.current_branch_name().map(str::to_owned));

    refs.update(cx, |r, cx| r.set_repo_id(Some("/repos/a".into()), cx));
    cx.run_until_parked();
    let older = fake.take_calls().pop().expect("refs.list");
    refs.update(cx, |r, cx| r.reload(cx));
    cx.run_until_parked();
    let newer = fake.take_calls().pop().expect("refs.list");

    fake.answer(newer.id, Ok(json!(head("feature"))));
    cx.run_until_parked();
    assert_eq!(branch(cx).as_deref(), Some("feature"));

    fake.answer(older.id, Ok(json!(head("main"))));
    cx.run_until_parked();
    assert_eq!(branch(cx).as_deref(), Some("feature"));
}
