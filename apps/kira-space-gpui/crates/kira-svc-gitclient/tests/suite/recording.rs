use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::support::{Sandbox, args, world};
use kira_base::clock::SystemClock;
use kira_svc_gitclient::{Input, RecordingRunner, Runner, Spec};
use kira_svc_oplog::{Log, Meta, Origin, status};
use tokio::time::timeout;

/// A repository and a runner that records into the log.
fn recorded(sandbox: &Sandbox) -> (PathBuf, Log, RecordingRunner) {
    let repo = sandbox.init("repo");
    let log = Log::new(Arc::new(SystemClock));
    let runner = RecordingRunner::new(sandbox.runner(), log.clone());
    (repo, log, runner)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_a_record_of_its_own_or_a_step() {
    let (world, sandbox) = (world(), Sandbox::new());
    let (repo, log, runner) = recorded(&sandbox);
    let git = Path::new("git");
    let spec = |list: &[&str], ok: &[i32]| Spec {
        dir: Some(repo.clone()),
        args: args(list),
        read_only: true,
        ok_exits: ok.to_vec(),
        ..Spec::default()
    };

    let call = world.call();
    // An expected exit 1, a failure, a piped process and a stream closed early.
    let absent = ["config", "--get", "kira.absent"];
    runner
        .run(&call, git, spec(&absent, &[1]))
        .await
        .expect("run");
    runner
        .run(&call, git, spec(&["-c", "a.b=c", "rev-parse", "nope"], &[]))
        .await
        .expect("run");
    let mut piped = runner
        .start(
            &call,
            git,
            spec(&["cat-file", "--batch"], &[]),
            Input::Piped,
        )
        .await
        .expect("start");
    piped.close().await;
    let mut early = runner
        .start(&call, git, spec(&["rev-list", "--all"], &[]), Input::Closed)
        .await
        .expect("start");
    early.close().await;

    let records = log.recent(10);
    let seen: Vec<_> = records
        .iter()
        .rev()
        .map(|record| (record.kind.as_str(), record.status.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            ("config", status::OK),
            ("rev-parse", status::ERROR),
            ("rev-list", status::OK),
        ]
    );
    let failed = &records[1];
    let error = failed.error.as_deref().unwrap_or_default();
    assert!(error.starts_with("exit 128\n\n"), "{error}");
    assert!(failed.background && failed.repo_name == "repo");

    let op = Arc::new(log.start(
        &Origin::default(),
        Meta {
            kind: "fetch".into(),
            ..Meta::default()
        },
    ));
    let mut call = world.call();
    call.op = Some(op.clone());
    runner
        .run(&call, git, spec(&["status"], &[]))
        .await
        .expect("run");
    op.finish(status::OK, "");
    let records = log.recent(10);
    assert_eq!(records.len(), 4);
    assert_eq!(records[0].steps.len(), 1);
    assert_eq!(records[0].steps[0].status, status::OK);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_run_is_cancelled() {
    let (world, sandbox) = (world(), Sandbox::new());
    let (repo, log, runner) = recorded(&sandbox);
    let spec = Spec {
        dir: Some(repo),
        args: args(&["-c", "alias.wait=!sleep 30", "wait"]),
        ..Spec::default()
    };

    let call = world.call();
    let run = runner.run(&call, Path::new("git"), spec);
    assert!(timeout(Duration::from_millis(200), run).await.is_err());

    assert_eq!(log.recent(1)[0].status, status::CANCELLED);
}
