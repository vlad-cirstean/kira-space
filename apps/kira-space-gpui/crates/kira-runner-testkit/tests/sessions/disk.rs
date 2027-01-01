//! Sessions on a full or slow disk.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use kira_runner_daemon::config::Config;
use kira_runner_daemon::sink::HookSink as _;
use kira_runner_journal::Kind;
use kira_runner_proto::message::{MODE_PIPE, MODE_PTY};
use kira_runner_proto::payload::{LinePayload, decode};
use kira_runner_testkit::disk::ChaosFs;
use tempfile::tempdir;

use crate::bed::{Bed, SlowSync, assert_dense, is, output, replay, sh, until, within};
use crate::harness::test;

/// A daemon whose journals are on a disk the test can fill.
fn on_chaos(state: &Path, change: impl FnOnce(&mut Config)) -> (Bed, ChaosFs) {
    let disk = ChaosFs::new(1);
    let bed = Bed::new(state, |config| {
        config.journal.fs = Arc::new(disk.clone());
        change(config);
    });
    (bed, disk)
}

#[test]
fn create_on_full_disk_keeps_manager_responsive() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let (bed, disk) = on_chaos(temp.path(), |_| {});
        disk.fill_after(0);
        let spawn = || {
            let (manager, spec) = (bed.manager.clone(), sh("stuck", MODE_PTY, "sleep 30"));
            tokio::spawn(async move { manager.create(spec).await.map(|(_, created)| created) })
        };
        let first = spawn();
        until(|| disk.counts().full > 0).await;
        assert!(bed.manager.list().is_empty() && bed.manager.session("stuck").is_none());
        let second = spawn();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!second.is_finished(), "a duplicate waits for the first");
        within(bed.manager.close()).await;
        assert!(within(first).await.expect("task").is_err());
        assert!(within(second).await.expect("task").is_err());
        bed.close().await;
    });
}

#[test]
fn close_with_live_session_on_full_disk() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let (bed, disk) = on_chaos(temp.path(), |_| {});
        let script = "while :; do echo line; sleep 0.05; done";
        let session = bed.start(sh("live", MODE_PTY, script)).await;
        disk.fill_after(0);
        until(|| session.info().paused).await;
        bed.close().await;
    });
}

#[test]
fn hook_queued_on_full_disk_lands_before_exit() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let (bed, disk) = on_chaos(temp.path(), |config| {
            config.journal.retry_initial = Duration::from_millis(2);
            config.journal.retry_max = Duration::from_millis(10);
        });
        let script = "read x; echo a; echo b; echo c";
        let session = bed.start(sh("h", MODE_PIPE, script)).await;
        disk.fill_after(0);
        session.queue_input(b"go\n".to_vec(), false).expect("input");
        until(|| session.info().paused).await;
        let manager = bed.manager.clone();
        let hook =
            tokio::spawn(async move { manager.append_hook("h", b"{}".to_vec(), None).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        disk.heal();
        let seq = within(hook).await.expect("task").expect("the queued hook");
        let records = replay(&session, 1).await;
        let exit = records.last().expect("records");
        assert!(
            is(exit, Kind::Exit) && seq < exit.seq,
            "{seq} and {}",
            exit.seq
        );
        bed.close().await;
    });
}

/// The grace bounds the wait for a holder of the output, never the journaling of output the child
/// already wrote.
#[test]
fn slow_journal_keeps_output_of_exited_child() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |config| {
            config.drain_grace = Duration::from_millis(100);
            config.journal.fs = Arc::new(SlowSync::stalled(Duration::from_millis(500)));
        });
        let script = "echo one; sleep 0.05; echo two; sleep 0.05; echo three";
        for mode in [MODE_PIPE, MODE_PTY] {
            let session = bed.start(sh(mode, mode, script)).await;
            let records = replay(&session, 1).await;
            assert_dense(&records, 1);
            let mut text = output(&records);
            for record in records.iter().filter(|record| is(record, Kind::Line)) {
                let line: LinePayload = decode(&record.payload).expect("line");
                text.push_str(&String::from_utf8_lossy(&line.text));
                text.push('\n');
            }
            assert_eq!(text, "one\ntwo\nthree\n", "{mode}");
        }
        bed.close().await;
    });
}
