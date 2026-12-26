//! The No repository panel reads the workspace's folders for itself. With none to offer, a failed
//! read says why and can be tried again.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Modifiers, TestAppContext, VisualTestContext};
use kira_backend::fake::Fake;
use kira_backend::message::WireError;
use kira_core::repos::CodeRepos;
use kira_core::stores::Shared;
use kira_ui::mark::record::{self, Child, Node};
use kira_wire::model::CodeRepo;
use kira_wire::{Empty, bridge, gitclient, gitrpc};
use support::REPO;

fn find<'a>(children: &'a [Child], testid: &str) -> Option<&'a Node> {
    children.iter().find_map(|child| match child {
        Child::Node(node) if node.testid == testid => Some(&**node),
        Child::Node(node) => find(&node.children, testid),
        Child::Text(_) => None,
    })
}

fn node(testid: &str, cx: &mut VisualTestContext) -> Option<Node> {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    find(&record::tree(), testid).cloned()
}

fn words(node: &Node) -> String {
    node.children
        .iter()
        .map(|child| match child {
            Child::Node(node) => words(node),
            Child::Text(text) => text.text.clone(),
        })
        .collect()
}

#[gpui::test]
fn a_failed_folder_list_says_why_and_is_read_again(cx: &mut TestAppContext) {
    let fake = Fake::new();
    let down = Arc::new(AtomicBool::new(true));
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.on(bridge::GIT_SERVICE_APP_INIT, |_| {
        Ok(gitrpc::AppInitResult {
            git: gitclient::GitStatus {
                kind: "ok".into(),
                ..Default::default()
            },
            ..Default::default()
        })
    });
    fake.on(bridge::GIT_SERVICE_REPO_OPEN, |_| {
        Ok(gitrpc::RepoOpenResult {
            kind: "notARepository".into(),
            ..Default::default()
        })
    });
    let answer = down.clone();
    fake.on(bridge::CODE_WORKSPACE_SERVICE_LIST_REPOS, move |_| {
        if answer.load(Ordering::SeqCst) {
            return Err(WireError {
                code: "E_X".into(),
                message: "the disk is gone".into(),
                details: None,
            });
        }
        Ok(vec![CodeRepo {
            id: REPO.into(),
            name: REPO.into(),
            root: "/r".into(),
            ..Default::default()
        }])
    });
    let (_, cx) = support::mount(&fake, cx);
    // While a folder is offered, the failed read stays unsaid.
    assert!(node("no-repository", cx).is_some());
    assert!(node("no-repository-refresh-error", cx).is_none());
    cx.update(|_, cx| {
        Shared::<CodeRepos>::get(cx).update(cx, |repos, cx| {
            repos.remove(REPO);
            cx.notify();
        });
    });
    cx.run_until_parked();

    let said = node("no-repository-refresh-error", cx).map(|n| words(&n));
    assert!(
        said.as_deref()
            .is_some_and(|s| s.contains("the disk is gone")),
        "{said:?}"
    );

    down.store(false, Ordering::SeqCst);
    let Some(retry) = node("no-repository-retry", cx) else {
        panic!("no retry");
    };
    cx.simulate_click(retry.bounds.center(), Modifiers::default());
    cx.run_until_parked();

    assert!(node("no-repository-refresh-error", cx).is_none());
    assert!(node("no-repository-retry", cx).is_none());
    assert!(node("no-repository", cx).is_some(), "no folder to pick");
}
