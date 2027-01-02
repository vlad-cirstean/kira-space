//! The web's cases for the writes: a carry that stashed nothing, an index that cannot come back,
//! a question overtaken by a repository switch, the force push's confirmed tip.

use std::sync::{Arc, Mutex};

use gpui::{AppContext as _, TestAppContext};
use kira_backend::Backend;
use kira_backend::fake::Fake;
use kira_backend::message::{Event, WireError};
use kira_core::clock::Clock;
use kira_query::{client, hub};
use kira_wire::gitpreflight::{CheckoutBlocker, PullBlocker};
use kira_wire::{Empty, bridge, channels, gitrpc};

use super::*;

struct Harness {
    fake: Arc<Fake>,
    refs: Entity<Refs>,
    ops: Entity<Ops>,
}

fn ok() -> OpResult {
    OpResult {
        ok: true,
        ..OpResult::default()
    }
}

fn stash(sha: &str) -> StashEntry {
    StashEntry {
        sha: sha.into(),
        message: "WIP on main: the user's own".into(),
        ..StashEntry::default()
    }
}

fn dirty_pull() -> PullPreflight {
    PullPreflight {
        strategy: gitpreflight::PullStrategy::MERGE,
        behind: 1,
        dirty: true,
        blockers: vec![PullBlocker::DIRTY_NON_FAST_FORWARD],
        ..PullPreflight::default()
    }
}

fn start(cx: &mut TestAppContext, script: impl FnOnce(&Fake)) -> Harness {
    let fake = Fake::new();
    let backend: Arc<dyn Backend> = fake.clone();
    fake.on(bridge::GIT_SERVICE_RESET_WINDOW, |_| Ok(Empty::default()));
    fake.on(bridge::GIT_SERVICE_STATUS_GET, |_| {
        Ok(StatusSummary::default())
    });
    fake.on(bridge::GIT_SERVICE_REFS_LIST, |_| {
        Ok(gitsession::RefsResult::default())
    });
    fake.on(bridge::GIT_SERVICE_REPO_SETTINGS_GET, |_| {
        Ok(crate::repo_settings::default_repo_settings())
    });
    fake.on(bridge::GIT_SERVICE_OP_RUN, |_| Ok(ok()));
    fake.on(bridge::GIT_SERVICE_REMOTE_RUN, |_| {
        Ok(RemoteOpResult {
            ok: true,
            ..RemoteOpResult::default()
        })
    });
    script(&fake);
    let (refs, ops) = cx.update(|cx| {
        Clock::install_system(cx);
        client::install(backend.clone(), cx);
        hub::install(backend.events(), cx);
        let window = GitWindow::of("w1", cx);
        let refs = cx.new(|cx| Refs::new(window.clone(), cx));
        let settings = cx.new(|cx| RepoSettings::new(window.clone(), cx));
        let ops = cx.new(|cx| Ops::new(window, refs.clone(), settings, cx));
        refs.update(cx, |refs, cx| refs.set_repo_id(Some("/repos/a".into()), cx));
        ops.update(cx, |ops, cx| ops.set_repo_id(Some("/repos/a".into()), cx));
        (refs, ops)
    });
    cx.run_until_parked();
    Harness { fake, refs, ops }
}

/// Each listing returns the next of `listings`, then the last again.
fn stash_listings(fake: &Fake, listings: Vec<Vec<StashEntry>>) {
    let left = Mutex::new(listings);
    fake.on(bridge::GIT_SERVICE_STASH_LIST, move |_| {
        let mut left = left.lock().expect("listings");
        let entries = if left.len() > 1 {
            left.remove(0)
        } else {
            left[0].clone()
        };
        Ok(gitrpc::StashListResult { entries })
    });
}

fn count(fake: &Fake, method: &str) -> usize {
    fake.calls().iter().filter(|c| c.method == method).count()
}

/// The op kinds run, in order.
fn ran(fake: &Fake) -> Vec<String> {
    fake.calls()
        .iter()
        .filter(|c| c.method == "GitService.OpRun")
        .map(|c| {
            let kind = &c.args[0]["params"]["op"]["kind"];
            kind.as_str().unwrap_or_default().to_owned()
        })
        .collect()
}

fn meets_dirty_tree(fake: &Fake) {
    fake.on(bridge::GIT_SERVICE_REMOTE_PULL_PREFLIGHT, |_| {
        Ok(dirty_pull())
    });
}

fn announcement(h: &Harness, cx: &mut TestAppContext) -> String {
    h.ops.read_with(cx, |ops, _| ops.announcement().to_owned())
}

/// Pulls `origin/main` and agrees to stash the dirty tree first.
fn pull_after_stashing(h: &Harness, cx: &mut TestAppContext) {
    h.ops.update(cx, |ops, cx| {
        ops.run_pull("origin".into(), "main".into(), None, cx)
    });
    cx.run_until_parked();
    h.ops.update(cx, |ops, cx| ops.resolve_pull(true, cx));
    cx.run_until_parked();
}

#[gpui::test]
async fn a_carry_that_stashed_nothing_leaves_the_users_stash(cx: &mut TestAppContext) {
    let h = start(cx, |fake| {
        meets_dirty_tree(fake);
        stash_listings(fake, vec![vec![stash("theirs")]]);
    });
    pull_after_stashing(&h, cx);
    assert_eq!(ran(&h.fake), ["stashPush"]);
    assert_eq!(announcement(&h, cx), "Pulled origin/main (merge)");
    assert!(!h.ops.read_with(cx, |ops, _| ops.busy()));
}

#[gpui::test]
async fn a_refused_index_restore_is_retried_once_without_it(cx: &mut TestAppContext) {
    let h = start(cx, |fake| {
        meets_dirty_tree(fake);
        stash_listings(fake, vec![vec![], vec![stash("carried")]]);
        let pops = Mutex::new(0);
        fake.on(bridge::GIT_SERVICE_OP_RUN, move |(args,)| {
            if args.params.op.kind != "stashPop" || !args.params.op.restore_index {
                return Ok(ok());
            }
            *pops.lock().expect("pops") += 1;
            Ok(OpResult {
                error: Some(gitsession::OpError {
                    kind: "StashIndexConflict".into(),
                    message: "conflicts in index".into(),
                }),
                ..OpResult::default()
            })
        });
    });
    pull_after_stashing(&h, cx);
    assert_eq!(ran(&h.fake), ["stashPush", "stashPop", "stashPop"]);
    let said = announcement(&h, cx);
    assert!(said.contains("Pulled origin/main (merge)"), "{said}");
    assert!(said.contains("came back unstaged"), "{said}");
}

#[gpui::test]
async fn a_rejected_pull_after_a_stash_says_the_changes_are_stashed(cx: &mut TestAppContext) {
    let h = start(cx, |fake| {
        meets_dirty_tree(fake);
        stash_listings(fake, vec![vec![]]);
        fake.on(bridge::GIT_SERVICE_REMOTE_RUN, |_| {
            Err::<RemoteOpResult, _>(WireError {
                code: "E_GIT".into(),
                message: "socket closed".into(),
                details: None,
            })
        });
    });
    pull_after_stashing(&h, cx);
    let said = announcement(&h, cx);
    assert!(said.contains("Couldn’t pull."), "{said}");
    assert!(said.contains("socket closed"), "{said}");
    assert!(said.contains("Your changes are stashed"), "{said}");
    assert!(!h.ops.read_with(cx, |ops, _| ops.busy()));
}

#[gpui::test]
async fn a_question_overtaken_by_a_repo_switch_runs_nothing(cx: &mut TestAppContext) {
    let h = start(cx, |fake| {
        fake.on(bridge::GIT_SERVICE_PREFLIGHT_CHECKOUT, |_| {
            Ok(CheckoutPreflight {
                verdict: "blocked".into(),
                blockers: vec![CheckoutBlocker {
                    kind: "blockedByTracked".into(),
                    paths: vec!["a.txt".into()],
                    ..CheckoutBlocker::default()
                }],
                routes: vec!["discard".into()],
                ..CheckoutPreflight::default()
            })
        });
        fake.on(bridge::GIT_SERVICE_REMOTE_PUSH_PREFLIGHT, |_| {
            Ok(PushPreflight::default())
        });
    });
    let checkout = |cx: &mut TestAppContext| {
        h.ops.update(cx, |ops, cx| {
            ops.run_checkout("feature".into(), CheckoutMode::Switch, cx)
        })
    };
    checkout(cx);
    cx.run_until_parked();
    assert!(
        h.ops
            .read_with(cx, |ops, _| ops.pending_checkout().is_some())
    );
    h.ops.update(cx, |ops, cx| {
        ops.set_repo_id(Some("/repos/b".into()), cx);
        ops.resolve_checkout(Some(CheckoutRoute::Discard), cx);
    });
    cx.run_until_parked();
    assert!(!h.ops.read_with(cx, |ops, _| ops.busy()));

    h.ops.update(cx, |ops, cx| {
        ops.run_force_push("origin".into(), "main".into(), cx)
    });
    cx.run_until_parked();
    h.ops.update(cx, |ops, cx| {
        ops.set_repo_id(Some("/repos/a".into()), cx);
    });
    cx.run_until_parked();
    assert_eq!(count(&h.fake, "GitService.OpRun"), 0);
    assert_eq!(count(&h.fake, "GitService.RemoteRun"), 0);
}

#[gpui::test]
async fn a_force_push_carries_the_tip_the_question_showed(cx: &mut TestAppContext) {
    let h = start(cx, |fake| {
        fake.on(bridge::GIT_SERVICE_REMOTE_PUSH_PREFLIGHT, |_| {
            Ok(PushPreflight {
                remote_tip: Some("abc".into()),
                protected_by: Some("main".into()),
                ..PushPreflight::default()
            })
        });
    });
    let force = |cx: &mut TestAppContext| {
        h.ops.update(cx, |ops, cx| {
            ops.run_force_push("origin".into(), "main".into(), cx)
        });
        cx.run_until_parked();
    };
    force(cx);
    h.ops.update(cx, |ops, cx| ops.resolve_force_push(None, cx));
    cx.run_until_parked();
    assert_eq!(count(&h.fake, "GitService.RemoteRun"), 0, "cancelled");

    force(cx);
    let route = ForcePushRoute {
        plain: false,
        confirm_token: Some("main".into()),
    };
    h.ops
        .update(cx, |ops, cx| ops.resolve_force_push(Some(route), cx));
    cx.run_until_parked();
    let calls = h.fake.calls();
    let run = calls
        .iter()
        .find(|c| c.method == "GitService.RemoteRun")
        .expect("the push");
    let params = &run.args[0]["params"];
    assert_eq!(params["kind"], "forcePush");
    assert_eq!(params["expectedRemoteTip"], "abc");
    assert_eq!(params["confirmToken"], "main");
    assert!(params.get("plainForce").is_none());
}

#[gpui::test]
async fn an_explicit_strategy_sends_no_rebase_merges(cx: &mut TestAppContext) {
    let h = start(cx, |fake| {
        fake.on(bridge::GIT_SERVICE_REMOTE_PULL_PREFLIGHT, |_| {
            Ok(PullPreflight {
                strategy: gitpreflight::PullStrategy::REBASE,
                rebase_merges: true,
                ..PullPreflight::default()
            })
        });
    });
    for explicit in [None, Some(gitpreflight::PullStrategy::REBASE)] {
        h.ops.update(cx, |ops, cx| {
            ops.run_pull("origin".into(), "main".into(), explicit, cx)
        });
        cx.run_until_parked();
    }
    let sent: Vec<bool> = h
        .fake
        .calls()
        .iter()
        .filter(|c| c.method == "GitService.RemoteRun")
        .map(|c| c.args[0]["params"]["rebaseMerges"] == true)
        .collect();
    assert_eq!(sent, [true, false]);
}

#[gpui::test]
async fn a_switch_to_a_branch_behind_offers_a_pull(cx: &mut TestAppContext) {
    let h = start(cx, |fake| {
        fake.on(bridge::GIT_SERVICE_REFS_LIST, |_| {
            Ok(gitsession::RefsResult {
                branches: vec![kira_wire::porcelain::RefRow {
                    short_name: "feature".into(),
                    upstream: Some("refs/remotes/origin/feature".into()),
                    track: serde_json::json!({ "ahead": 0, "behind": 3 }),
                    ..Default::default()
                }],
                ..Default::default()
            })
        });
        fake.on(bridge::GIT_SERVICE_PREFLIGHT_CHECKOUT, |_| {
            Ok(CheckoutPreflight {
                verdict: "clean".into(),
                ..CheckoutPreflight::default()
            })
        });
        fake.on(bridge::GIT_SERVICE_REMOTE_PULL_PREFLIGHT, |_| {
            Ok(PullPreflight::default())
        });
    });
    assert!(
        h.refs
            .read_with(cx, |refs, _| refs.branch("feature").is_some())
    );
    let switch = |mode, cx: &mut TestAppContext| {
        h.ops
            .update(cx, |ops, cx| ops.run_checkout("feature".into(), mode, cx));
        cx.run_until_parked();
    };
    switch(CheckoutMode::Detach, cx);
    assert!(
        h.ops
            .read_with(cx, |ops, _| ops.pending_post_checkout_pull().is_none())
    );
    switch(CheckoutMode::Switch, cx);
    let offered = h.ops.read_with(cx, |ops, _| {
        ops.pending_post_checkout_pull()
            .map(|p| (p.remote.clone(), p.behind))
    });
    assert_eq!(offered, Some(("origin".into(), 3)));
    h.ops
        .update(cx, |ops, cx| ops.resolve_post_checkout_pull(true, cx));
    cx.run_until_parked();
    assert_eq!(count(&h.fake, "GitService.RemoteRun"), 1);
}

#[test]
fn a_remote_comes_only_from_a_remote_tracking_upstream() {
    assert_eq!(
        remote_from_upstream_ref("refs/remotes/upstream/main"),
        Some("upstream")
    );
    assert_eq!(remote_from_upstream_ref("refs/heads/main"), None);
}

#[gpui::test]
async fn auto_stash_follows_the_repository_setting(cx: &mut TestAppContext) {
    for setting in [false, true] {
        let h = start(cx, |fake| {
            fake.on(bridge::GIT_SERVICE_PREFLIGHT_CHECKOUT, |_| {
                Ok(CheckoutPreflight {
                    verdict: "blocked".into(),
                    routes: vec!["autoStash".into()],
                    ..CheckoutPreflight::default()
                })
            });
        });
        h.ops.update(cx, |ops, cx| {
            ops.settings.update(cx, |settings, cx| {
                let mut next = crate::repo_settings::default_repo_settings();
                next.kira_space_checkout_auto_stash = setting;
                settings.take(next, cx);
            });
            ops.run_checkout("feature".into(), CheckoutMode::Switch, cx)
        });
        cx.run_until_parked();
        let asked = h
            .ops
            .read_with(cx, |ops, _| ops.pending_checkout().is_some());
        assert_eq!(asked, !setting);
        assert_eq!(count(&h.fake, "GitService.OpRun"), usize::from(setting));
        if setting {
            let calls = h.fake.calls();
            let run = calls
                .iter()
                .find(|c| c.method == "GitService.OpRun")
                .expect("the checkout");
            assert_eq!(run.args[0]["params"]["op"]["autoStash"], true);
        }
    }
}

#[gpui::test]
async fn lost_events_read_the_state_again(cx: &mut TestAppContext) {
    let h = start(cx, |_| {});
    let status = count(&h.fake, "GitService.StatusGet");
    let refs = count(&h.fake, "GitService.RefsList");

    // More than the hub's backlog holds: it drops them and reads again.
    for _ in 0..5_000 {
        h.fake.emit(Event {
            channel: "test:noise".into(),
            window: None,
            focused: false,
            payload: serde_json::Value::Null,
        });
    }
    cx.run_until_parked();
    assert!(count(&h.fake, "GitService.StatusGet") > status);
    assert!(count(&h.fake, "GitService.RefsList") > refs);

    // A refused event names no repository that can be trusted.
    let status = count(&h.fake, "GitService.StatusGet");
    h.fake.emit(Event {
        channel: channels::GIT_AUTO_FETCH_CHANGED.name().into(),
        window: None,
        focused: false,
        payload: serde_json::json!({ "repoId": 1 }),
    });
    cx.run_until_parked();
    assert!(count(&h.fake, "GitService.StatusGet") > status);
}
