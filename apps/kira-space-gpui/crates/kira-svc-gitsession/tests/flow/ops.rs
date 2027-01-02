use std::sync::Arc;
use std::time::Duration;

use kira_svc_gitsession::{Hold, OpExtras};
use kira_wire::gitsession::{OpRequest, OpResult};

use crate::fixture::{Fixture, SOON, eventually, run};

const LINGER: Duration = Duration::from_secs(60);

fn op(kind: &str, set: impl FnOnce(&mut OpRequest)) -> OpRequest {
    let mut request = OpRequest {
        kind: kind.to_owned(),
        ..OpRequest::default()
    };
    set(&mut request);
    request
}

async fn apply(fixture: &Fixture, entry: &Hold, request: OpRequest) -> OpResult {
    entry.run_op(&fixture.call, request).await.unwrap()
}

fn refused(result: &OpResult) -> &str {
    result
        .error
        .as_ref()
        .map_or("", |error| error.kind.as_str())
}

#[test]
fn a_checkout_stashes_local_changes_and_a_stale_or_conflicting_pop_is_refused() {
    run(LINGER, async |fixture: Fixture| {
        fixture.commit_file("f", "base\n").await;
        fixture.git(&["switch", "-q", "-c", "other"]).await;
        fixture.commit_file("f", "theirs\n").await;
        fixture.git(&["switch", "-q", "main"]).await;
        fixture.write("f", "mine\n");
        let entry = fixture.hold().await;

        let checkout = op("checkout", |r| {
            r.target = "other".to_owned();
            r.auto_stash = true;
        });
        let done = apply(&fixture, &entry, checkout).await;
        assert!(done.ok, "{:?}", done.error);
        assert_eq!(done.head.name, "other");

        let stashes = entry.stash_list(&fixture.call).await.unwrap();
        let sha = stashes[0].sha.clone();
        let stale = op("stashDrop", |r| r.sha = "0".repeat(40));
        assert_eq!(refused(&apply(&fixture, &entry, stale).await), "NotFound");

        let pop = op("stashPop", |r| r.sha = sha);
        assert_eq!(
            refused(&apply(&fixture, &entry, pop).await),
            "StashConflict"
        );
        assert_eq!(entry.stash_list(&fixture.call).await.unwrap().len(), 1);

        let records = fixture.log.recent(10);
        let kinds: Vec<_> = records.iter().map(|record| record.kind.as_str()).collect();
        assert_eq!(kinds, ["stashPop", "stashDrop", "checkout"]);
    });
}

#[test]
fn a_dirty_worktree_is_removed_only_with_the_token_of_what_was_seen() {
    run(LINGER, async |fixture: Fixture| {
        let entry = fixture.hold().await;
        let outside = tempfile::tempdir().unwrap();
        let beside = outside.path().join("tree").to_string_lossy().into_owned();
        let add = |path: &str| {
            op("worktreeAdd", |r| {
                r.path = path.to_owned();
                r.mode = "newBranch".to_owned();
                r.branch = "side".to_owned();
                r.start_point = "main".to_owned();
            })
        };
        let done = apply(&fixture, &entry, add(&beside)).await;
        assert!(done.ok, "{:?}", done.error);
        std::fs::write(outside.path().join("tree/new"), "x").unwrap();

        let remove = |token: Option<String>| {
            op("worktreeRemove", |r| {
                r.path = beside.clone();
                r.confirm_token = token;
            })
        };
        let unasked = apply(&fixture, &entry, remove(None)).await;
        assert_eq!(refused(&unasked), "ConfirmationRequired");
        let seen = entry
            .preflight_worktree_remove(&fixture.call, &beside)
            .await
            .unwrap();
        std::fs::write(outside.path().join("tree/newer"), "x").unwrap();
        let moved_on = apply(&fixture, &entry, remove(Some(seen.confirm_token))).await;
        assert_eq!(refused(&moved_on), "ConfirmationRequired");

        let seen = entry
            .preflight_worktree_remove(&fixture.call, &beside)
            .await
            .unwrap();
        let trash = outside.path().join("trash");
        let extras = OpExtras {
            move_aside_to: Some(trash.clone()),
            ..OpExtras::default()
        };
        let done = entry
            .run_op_with(&fixture.call, remove(Some(seen.confirm_token)), extras)
            .await
            .unwrap();
        assert!(done.ok, "{:?}", done.error);
        assert!(
            trash.join("newer").exists(),
            "the folder moved, not deleted"
        );
        assert_eq!(entry.worktrees(&fixture.call).await.unwrap().len(), 1);
    });
}

#[test]
fn a_caller_that_leaves_does_not_stop_a_write_halfway() {
    run(LINGER, async |fixture: Fixture| {
        let entry = fixture.hold().await;
        let create = op("branchCreate", |r| {
            r.name = "tracked".to_owned();
            r.start_point = "main".to_owned();
            r.track = Some("main".to_owned());
        });
        let shared = Arc::clone(&entry);
        let call = fixture.call.clone();
        // One poll starts the task of the write; then the caller is gone.
        let waiting = shared.run_op(&call, create);
        tokio::select! {
            biased;
            _ = waiting => {}
            () = std::future::ready(()) => {}
        }
        eventually("the record ends", || {
            let records = fixture.log.recent(1);
            records.first().is_some_and(|record| record.status == "ok")
        })
        .await;
        fixture.git(&["rev-parse", "tracked@{upstream}"]).await;
        assert!(!fixture.path(".git/index.lock").exists());
    });
}

/// Returns once a write waits for the gate, behind the read permit the caller holds: new reads
/// queue after it. Whatever the write's operation read before asking, it has read.
async fn write_queued(fixture: &Fixture, entry: &Hold) {
    let blocked = async {
        let wait = Duration::from_millis(50);
        while tokio::time::timeout(wait, entry.repo.read(&fixture.call.ctx))
            .await
            .is_ok()
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    assert!(
        tokio::time::timeout(SOON, blocked).await.is_ok(),
        "a write queues"
    );
}

#[test]
fn a_queued_stash_drop_refuses_the_stash_that_moved_into_its_place() {
    run(LINGER, async |fixture: Fixture| {
        fixture.commit_file("f", "base\n").await;
        fixture.write("f", "first\n");
        fixture.git(&["stash", "push", "-q", "-m", "first"]).await;
        let entry = fixture.hold().await;
        let sha = entry.stash_list(&fixture.call).await.unwrap()[0]
            .sha
            .clone();

        let gate = entry.repo.read(&fixture.call.ctx).await.unwrap();
        let drop_it = apply(&fixture, &entry, op("stashDrop", |r| r.sha = sha));
        let meanwhile = async {
            write_queued(&fixture, &entry).await;
            fixture.write("f", "second\n");
            fixture.git(&["stash", "push", "-q", "-m", "second"]).await;
            drop(gate);
        };
        let (dropped, ()) = tokio::join!(drop_it, meanwhile);

        assert_eq!(refused(&dropped), "NotFound");
        assert_eq!(entry.stash_list(&fixture.call).await.unwrap().len(), 2);
    });
}

#[test]
fn a_queued_worktree_discard_refuses_a_file_written_while_it_waited() {
    run(LINGER, async |fixture: Fixture| {
        let outside = tempfile::tempdir().unwrap();
        let tree = outside.path().join("tree");
        let path = tree.to_string_lossy().into_owned();
        fixture
            .git(&["worktree", "add", "-q", "--detach", &path])
            .await;
        std::fs::write(tree.join("seen"), "x").unwrap();
        let entry = fixture.hold().await;
        let check = entry
            .preflight_worktree_remove(&fixture.call, &path)
            .await
            .unwrap();

        let gate = entry.repo.read(&fixture.call.ctx).await.unwrap();
        let remove = op("worktreeRemove", |r| {
            r.path = path.clone();
            r.confirm_token = Some(check.confirm_token);
        });
        let removal = apply(&fixture, &entry, remove);
        let meanwhile = async {
            write_queued(&fixture, &entry).await;
            std::fs::write(tree.join("unseen"), "x").unwrap();
            drop(gate);
        };
        let (removed, ()) = tokio::join!(removal, meanwhile);

        assert_eq!(refused(&removed), "ConfirmationRequired");
        assert!(tree.join("unseen").exists());
    });
}
