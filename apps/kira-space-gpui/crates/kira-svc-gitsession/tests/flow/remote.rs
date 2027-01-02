use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_svc_gitsession::{Hold, RemoteClient};
use kira_wire::codes;
use kira_wire::gitrpc::RemoteRunParams;
use kira_wire::gitsession::{RemoteOpResult, RemoteProgress};

use crate::fixture::{Fixture, eventually, run};

const LINGER: Duration = Duration::from_secs(60);

fn params(kind: &str, set: impl FnOnce(&mut RemoteRunParams)) -> RemoteRunParams {
    let mut params = RemoteRunParams {
        kind: kind.to_owned(),
        remote: "origin".to_owned(),
        branch: "main".to_owned(),
        ..RemoteRunParams::default()
    };
    set(&mut params);
    params
}

fn refused(result: &RemoteOpResult) -> &str {
    result
        .error
        .as_ref()
        .map_or("", |error| error.kind.as_str())
}

/// A bare remote that holds `main`, and a second clone of it.
struct Remote {
    folder: tempfile::TempDir,
}

impl Remote {
    async fn new(fixture: &Fixture) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let bare = folder.path().join("bare");
        let bare = bare.to_string_lossy();
        fixture.commit_file("f", "one\n").await;
        fixture.git(&["init", "-q", "--bare", &bare]).await;
        fixture.git(&["remote", "add", "origin", &bare]).await;
        fixture.git(&["push", "-q", "-u", "origin", "main"]).await;
        Self { folder }
    }

    /// Someone else's commit on the remote's `main`.
    async fn advance(&self, fixture: &Fixture) {
        let bare = self.folder.path().join("bare");
        let other = self.folder.path().join("other");
        let (bare, other) = (bare.to_string_lossy(), other.to_string_lossy());
        fixture
            .git(&["clone", "-q", "-b", "main", &bare, &other])
            .await;
        let commit = [
            "-C",
            &other,
            "-c",
            "user.name=o",
            "-c",
            "user.email=o@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "theirs",
        ];
        fixture.git(&commit).await;
        fixture.git(&["-C", &other, "push", "-q"]).await;
    }
}

async fn transfer(fixture: &Fixture, entry: &Hold, params: RemoteRunParams) -> RemoteOpResult {
    let client = Some(RemoteClient::default());
    entry
        .run_remote(&fixture.call, params, client)
        .await
        .unwrap()
}

#[test]
fn a_rejected_push_a_stale_lease_and_a_diverged_pull_are_named() {
    run(LINGER, async |fixture: Fixture| {
        let remote = Remote::new(&fixture).await;
        let entry = fixture.hold().await;
        let seen = entry
            .push_preflight(&fixture.call, "origin", "main")
            .await
            .unwrap();
        assert_eq!(seen.protected_by.as_deref(), Some("main"));
        remote.advance(&fixture).await;
        fixture.commit_file("f", "mine\n").await;

        let push = transfer(&fixture, &entry, params("push", |_| {})).await;
        assert_eq!(refused(&push), "NonFastForward");

        let unconfirmed = params("forcePush", |p| {
            p.expected_remote_tip = seen.remote_tip.clone();
        });
        let unconfirmed = transfer(&fixture, &entry, unconfirmed).await;
        assert_eq!(refused(&unconfirmed), "ProtectedBranch");

        let lines = Arc::new(Mutex::new(Vec::<RemoteProgress>::new()));
        let heard = lines.clone();
        let client = RemoteClient {
            progress: Some(Arc::new(move |line| heard.lock().unwrap().push(line))),
            ..RemoteClient::default()
        };
        let fetched = entry
            .run_remote(&fixture.call, params("fetch", |_| {}), Some(client))
            .await
            .unwrap();
        assert!(fetched.ok, "{:?}", fetched.error);
        assert_eq!(fetched.updates.len(), 1);
        assert!(!fetched.updates[0].forced);

        let stale = params("forcePush", |p| {
            p.expected_remote_tip = seen.remote_tip.clone();
            p.confirm_token = "main".to_owned();
        });
        let stale = transfer(&fixture, &entry, stale).await;
        assert_eq!(refused(&stale), "LeaseViolation");

        let pull = transfer(&fixture, &entry, params("pull", |_| {})).await;
        assert!(!pull.ok, "fast forward only cannot take a diverged branch");
        let merge = params("pull", |p| p.strategy = "merge".to_owned());
        let merged = transfer(&fixture, &entry, merge).await;
        assert!(merged.ok, "{:?}", merged.error);
        let pushed = transfer(&fixture, &entry, params("push", |_| {})).await;
        assert!(pushed.ok, "{:?}", pushed.error);
        assert_eq!(pushed.updates.len(), 1);
    });
}

#[test]
fn a_hanging_fetch_refuses_a_second_operation_and_ends_on_cancel_or_close() {
    run(LINGER, async |fixture: Fixture| {
        let _remote = Remote::new(&fixture).await;
        let slow = "sleep 30; git-upload-pack";
        fixture
            .git(&["config", "remote.origin.uploadpack", slow])
            .await;
        let entry = fixture.hold().await;
        for close in [false, true] {
            let meanwhile = async {
                eventually("the fetch may be cancelled", || {
                    let records = fixture.log.recent(1);
                    records.first().is_some_and(|record| record.cancellable)
                })
                .await;
                let second = transfer(&fixture, &entry, params("push", |_| {})).await;
                assert_eq!(refused(&second), "OperationInProgress");
                if close {
                    fixture.registry.close().await;
                } else {
                    assert!(entry.cancel_remote());
                }
            };
            let client = Some(RemoteClient::default());
            let fetch = entry.run_remote(&fixture.call, params("fetch", |_| {}), client);
            if close {
                let both = async { tokio::join!(fetch, meanwhile) };
                // The read-back of a torn down entry may fail, but the run ends.
                let ended = tokio::time::timeout(Duration::from_secs(10), both).await;
                assert!(ended.is_ok(), "close ends the fetch");
            } else {
                let (done, ()) = tokio::join!(fetch, meanwhile);
                let done = done.unwrap();
                assert_eq!(refused(&done), "Cancelled");
                assert!(!entry.cancel_remote(), "the slot is free");
            }
        }
    });
}

#[test]
fn a_remote_or_revision_that_reads_as_a_flag_never_reaches_git() {
    run(LINGER, async |fixture: Fixture| {
        let _remote = Remote::new(&fixture).await;
        let entry = fixture.hold().await;
        let call = &fixture.call;
        let marker = fixture.path("ran");
        let upload = format!("--upload-pack=touch '{}'; false", marker.display());
        let fetch = params("fetch", |p| p.remote = upload);
        let client = Some(RemoteClient::default());
        let fetched = entry.run_remote(call, fetch, client).await;
        assert!(!marker.exists(), "git ran the caller's command");
        assert_eq!(fetched.unwrap_err().code(), codes::BAD_REQUEST);

        let written = fixture.path("f");
        let output = format!("--output={}", written.display());
        let target = entry.go_to_target(call, &output, "f").await;
        let text = std::fs::read_to_string(&written).unwrap();
        assert_eq!(text, "one\n", "git wrote the caller's file");
        assert_eq!(target.unwrap_err().code(), codes::BAD_REQUEST);
    });
}
