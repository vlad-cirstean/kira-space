//! What the next daemon makes of the journals an earlier one left.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use kira_process::{Pid, own_env, start};
use kira_runner_journal::Kind;
use kira_runner_proto::message::{MODE_PIPE, MODE_PTY};
use kira_runner_proto::payload::{ExitPayload, decode};
use rustix::process::test_kill_process_group;
use tempfile::tempdir;

use crate::bed::{Bed, is, replay, session_dir, sh, until, within};
use crate::harness::test;

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("folder");
    for entry in fs::read_dir(from).expect("folder") {
        let entry = entry.expect("entry");
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().expect("type").is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(from, to).expect("file");
        }
    }
}

fn meta(state: &Path, id: &str) -> serde_json::Value {
    let bytes = fs::read(session_dir(state, id).join("session.json")).expect("meta");
    serde_json::from_slice(&bytes).expect("json")
}

#[test]
fn restart_ends_leftover_session() {
    test(async || {
        let (first, second) = (tempdir().expect("dir"), tempdir().expect("dir"));
        let old = Bed::new(first.path(), |_| {});
        let running = old.start(sh("crash", MODE_PTY, "sleep 60")).await;
        // The pid is in the meta file: a crash now leaves a leftover.
        assert!(meta(first.path(), "crash")["pid"].as_i64() > Some(0));
        copy(first.path(), second.path());
        let new = Bed::new(second.path(), |_| {});
        let session = new.manager.session("crash").expect("reopened");
        let info = session.info();
        assert!(!info.running && info.exit.is_some_and(|exit| exit.lost));
        within(running.done().cancelled()).await;
        let records = replay(&session, 1).await;
        let last = records.last().expect("records");
        assert!(is(last, Kind::Exit));
        assert!(decode::<ExitPayload>(&last.payload).expect("exit").lost);
        new.close().await;
        old.close().await;
    });
}

fn segment(state: &Path, log: &str) -> PathBuf {
    let mut segments: Vec<_> = fs::read_dir(session_dir(state, "done").join(log))
        .expect("log folder")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "seg"))
        .collect();
    segments.sort();
    segments.pop().expect("a segment")
}

fn damage(path: &Path, bytes: &[u8]) {
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(path)
        .expect("segment");
    file.write_all(bytes).expect("write");
}

/// A kill between journaling the exit and writing the meta file must not add a lost exit behind
/// the real one, also when recovery marks a damaged log behind it.
async fn keeps_the_exit(corrupt: bool, torn: bool) {
    let temp = tempdir().expect("temp dir");
    let old = Bed::new(temp.path(), |_| {});
    let session = old.start(sh("done", MODE_PTY, "echo hi; exit 3")).await;
    within(session.done().cancelled()).await;
    old.close().await;
    let mut noted = meta(temp.path(), "done");
    let fields = noted.as_object_mut().expect("object");
    fields.insert("exited".into(), false.into());
    fields.insert("exit".into(), serde_json::Value::Null);
    let bytes = serde_json::to_vec(&noted).expect("json");
    fs::write(session_dir(temp.path(), "done").join("session.json"), bytes).expect("meta");
    if corrupt {
        // A zero length is a bad record that is not at the end, so not a torn tail.
        damage(&segment(temp.path(), "output"), &[0; 16]);
    }
    if torn {
        // A record of 16 bytes that stops after one.
        damage(&segment(temp.path(), "events"), &[16, 1]);
    }
    let new = Bed::new(temp.path(), |_| {});
    let session = new.manager.session("done").expect("reopened");
    let exit = session.info().exit.expect("an exit");
    assert!(!exit.lost && exit.code == 3, "{exit:?}");
    let records = replay(&session, 1).await;
    let exits = records
        .iter()
        .filter(|record| is(record, Kind::Exit))
        .count();
    let last = if corrupt { Kind::Gap } else { Kind::Exit };
    assert_eq!(exits, 1);
    assert!(is(records.last().expect("records"), last));
    new.close().await;
}

#[test]
fn restart_keeps_journaled_exit() {
    test(async || {
        keeps_the_exit(false, false).await;
        keeps_the_exit(true, false).await;
        keeps_the_exit(true, true).await;
    });
}

/// The parent-death signal ends the leader only: members it forked live on, and the next daemon
/// must end them.
#[test]
fn kill_stale_leader_gone() {
    test(async || {
        let argv = ["sh", "-c", "sleep 600 >/dev/null 2>&1 & exit 0"].map(Into::into);
        let mut leader = start::piped(&argv, own_env(), None).expect("start");
        within(leader.child.wait()).await.expect("exit");
        let group: Pid = leader.pid;
        test_kill_process_group(group).expect("a member lives");
        let temp = tempdir().expect("temp dir");
        let dir = session_dir(temp.path(), "gone");
        fs::create_dir_all(&dir).expect("folder");
        let noted = serde_json::json!({
            "mode": MODE_PIPE,
            "pid": group.as_raw_nonzero().get(),
            "startMs": 1,
        });
        fs::write(dir.join("session.json"), noted.to_string()).expect("meta");
        let bed = Bed::new(temp.path(), |_| {});
        until(|| test_kill_process_group(group).is_err()).await;
        bed.close().await;
    });
}
