use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use kira_git_porcelain::log::WalkSpec;
use kira_git_porcelain::path::wire_text;
use kira_svc_gitsession::{ChangeKind, Conn, RemoteClient};
use kira_svc_oplog::Origin;
use kira_wire::gitrpc::RemoteRunParams;
use kira_wire::gitsession::OpRequest;

use crate::fixture::{Fixture, SOON, eventually, run};

const LINGER: Duration = Duration::from_secs(60);

fn fetch() -> RemoteRunParams {
    RemoteRunParams {
        kind: "fetch".to_owned(),
        remote: "origin".to_owned(),
        ..RemoteRunParams::default()
    }
}

/// A remote whose answers wait `seconds`, kept as long as the folder.
async fn slow_remote(fixture: &Fixture, seconds: u32) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let url = folder.path().to_str().unwrap().to_owned();
    fixture.git(&["init", "-q", "--bare", &url]).await;
    fixture.git(&["remote", "add", "origin", &url]).await;
    fixture.git(&["push", "-q", "-u", "origin", "main"]).await;
    let pack = format!("sleep {seconds}; git-upload-pack");
    fixture
        .git(&["config", "remote.origin.uploadpack", &pack])
        .await;
    folder
}

/// The git processes that run in `folder`.
fn git_running_in(folder: &Path) -> usize {
    let processes = std::fs::read_dir("/proc").unwrap().flatten();
    processes
        .filter(|process| {
            let at = process.path();
            std::fs::read(at.join("comm")).is_ok_and(|name| name.starts_with(b"git"))
                && std::fs::read_link(at.join("cwd")).is_ok_and(|cwd| cwd.starts_with(folder))
        })
        .count()
}

async fn cancellable(fixture: &Fixture) {
    eventually("the fetch runs", || {
        let records = fixture.log.recent(5);
        records.iter().any(|record| record.cancellable)
    })
    .await;
}

#[test]
fn closing_while_a_write_a_fetch_and_a_walk_run_leaves_no_git() {
    run(LINGER, async |fixture: Fixture| {
        fixture.commit_file("f", "one\n").await;
        fixture.commit_file("f", "two\n").await;
        let _remote = slow_remote(&fixture, 30).await;
        let hook = fixture.path(".git/hooks/post-checkout");
        std::fs::write(&hook, "#!/bin/sh\nsleep 1\n").unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

        let conn = Conn::new(Origin::default(), true, Arc::new(|_| {}), None);
        let (call, path) = (&fixture.call, fixture.path(""));
        let repo = conn
            .open(&fixture.registry, call, Path::new("git"), &path)
            .await
            .unwrap()
            .repo_id;
        let walk = conn
            .walk(&repo, WalkSpec::default(), 1, None)
            .await
            .unwrap();
        assert!(walk.load_more(call, 1).await.unwrap());
        let entry = conn.entry(&repo).unwrap();

        let checkout = OpRequest {
            kind: "branchCreate".to_owned(),
            name: "topic".to_owned(),
            checkout: true,
            ..OpRequest::default()
        };
        let write = entry.run_op(call, checkout);
        let transfer = entry.run_remote(call, fetch(), Some(RemoteClient::default()));
        let close = async {
            cancellable(&fixture).await;
            eventually("the write runs", || fixture.path(".git/HEAD").exists()).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            conn.close().await;
            fixture.registry.close().await;
        };
        let all = async { tokio::join!(write, transfer, close) };
        assert!(
            tokio::time::timeout(SOON, all).await.is_ok(),
            "close returns"
        );
        eventually("no git is left", || git_running_in(&path) == 0).await;
        assert!(!fixture.path(".git/index.lock").exists());
    });
}

#[test]
fn an_extension_hears_before_a_subscriber_and_stops_before_the_fetch_is_cut() {
    run(LINGER, async |fixture: Fixture| {
        let _remote = slow_remote(&fixture, 30).await;
        let entry = fixture.hold().await;
        let order = fixture.counting.order.clone();
        let heard = order.clone();
        let _subscription = entry.subscribe(move |kind| {
            if kind == ChangeKind::Refs {
                heard.lock().unwrap().push("subscriber hears");
            }
        });
        fixture.git(&["switch", "-q", "-c", "topic"]).await;
        eventually("the change is heard", || {
            order.lock().unwrap().contains(&"subscriber hears")
        })
        .await;
        assert_eq!(order.lock().unwrap()[0], "extension hears");

        let transfer = async {
            entry
                .run_remote(&fixture.call, fetch(), Some(RemoteClient::default()))
                .await
                .ok();
            order.lock().unwrap().push("fetch ends");
        };
        let close = async {
            cancellable(&fixture).await;
            order.lock().unwrap().clear();
            fixture.registry.close().await;
        };
        tokio::join!(transfer, close);
        let order = order.lock().unwrap();
        let at = |what| order.iter().position(|one| *one == what).unwrap();
        assert!(at("extension stops") < at("fetch ends"));
    });
}

#[test]
fn a_pull_refuses_a_head_that_moved_while_it_fetched() {
    run(LINGER, async |fixture: Fixture| {
        let _remote = slow_remote(&fixture, 1).await;
        let entry = fixture.hold().await;
        let pull = RemoteRunParams {
            kind: "pull".to_owned(),
            remote: "origin".to_owned(),
            branch: "main".to_owned(),
            ..RemoteRunParams::default()
        };
        let transfer = entry.run_remote(&fixture.call, pull, Some(RemoteClient::default()));
        let switch = async {
            cancellable(&fixture).await;
            fixture.git(&["switch", "-q", "-c", "topic"]).await;
        };
        let (done, ()) = tokio::join!(transfer, switch);
        let error = done.unwrap().error.unwrap();
        assert_eq!(error.kind, "BranchChanged", "{}", error.message);
    });
}

#[test]
fn stash_and_worktree_paths_that_are_no_utf8_work() {
    run(LINGER, async |fixture: Fixture| {
        let name = OsStr::from_bytes(b"caf\xe9");
        std::fs::write(fixture.path("").join(name), "x").unwrap();
        let entry = fixture.hold().await;
        let call = &fixture.call;
        let push = OpRequest {
            kind: "stashPush".to_owned(),
            include_untracked: true,
            ..OpRequest::default()
        };
        assert!(entry.run_op(call, push).await.unwrap().ok);
        let sha = entry.stash_list(call).await.unwrap()[0].sha.clone();
        let shown = entry.stash_show(call, &sha).await.unwrap();
        assert_eq!(shown.changes[0].path, wire_text(name.as_bytes()));
        let pop = OpRequest {
            kind: "stashPop".to_owned(),
            sha,
            ..OpRequest::default()
        };
        assert!(entry.run_op(call, pop).await.unwrap().ok);
        assert!(fixture.path("").join(name).exists());

        let outside = tempfile::tempdir().unwrap();
        let tree = outside.path().join(name);
        let added = std::process::Command::new("git")
            .current_dir(fixture.path(""))
            .args(["worktree", "add", "-q", "--detach"])
            .arg(&tree)
            .status()
            .unwrap();
        assert!(added.success());
        let listed = entry.worktrees(call).await.unwrap();
        let wire = listed.last().unwrap().path.clone();
        assert!(wire.ends_with(&wire_text(name.as_bytes())));
        let check = entry.preflight_worktree_remove(call, &wire).await.unwrap();
        assert!(check.blockers.is_empty(), "{:?}", check.blockers);
        let remove = OpRequest {
            kind: "worktreeRemove".to_owned(),
            path: wire,
            ..OpRequest::default()
        };
        let removed = entry.run_op(call, remove).await.unwrap();
        assert!(removed.ok, "{:?}", removed.error);
        assert!(!tree.exists());
    });
}
