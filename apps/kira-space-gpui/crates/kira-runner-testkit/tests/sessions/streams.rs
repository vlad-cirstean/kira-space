//! What attach streams, spawns and controls of live sessions do.

use std::collections::HashMap;
use std::fs;
use std::time::Duration;

use kira_runner_daemon::attach::AttachError;
use kira_runner_daemon::error::Error;
use kira_runner_daemon::sink::HookSink as _;
use kira_runner_journal::{GapReason, Kind, decode_gap};
use kira_runner_proto::message::{
    META_RESIZE, MODE_PIPE, MODE_PTY, STREAM_STDERR, STREAM_STDOUT, SpawnSpec,
};
use kira_runner_proto::payload::{ExitPayload, LinePayload, MetaPayload, decode};
use tempfile::tempdir;

use crate::bed::{
    Bed, SlowSync, assert_dense, attach, attach_as, is, output, replay, session_dir, sh, until,
    within,
};
use crate::harness::test;

const ECHO_FOREVER: &str = "while :; do echo x; sleep 0.005; done";

#[test]
fn attach_handoff_equals_replay() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |_| {});
        let script = "i=0; while [ $i -lt 200 ]; do echo line$i; i=$((i+1)); sleep 0.002; done";
        let session = bed.start(sh("pty1", MODE_PTY, script)).await;
        let live = replay(&session, 1).await;
        assert_dense(&live, 1);
        assert_eq!(replay(&session, 1).await, live);
        let text = output(&live);
        for i in 0..200 {
            assert!(text.contains(&format!("line{i}\n")), "line{i} missing");
        }
        let middle = live.len() / 2;
        assert_eq!(replay(&session, live[middle].seq).await, live[middle..]);
        let last = live.last().expect("records");
        assert!(is(last, Kind::Exit));
        let exit: ExitPayload = decode(&last.payload).expect("exit");
        assert_eq!(exit.code, 0);
        bed.close().await;
    });
}

#[test]
fn pipe_session_lines_and_exit() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |_| {});
        let spec = SpawnSpec {
            stdin: b"hi\n".to_vec(),
            close_stdin: true,
            ..sh(
                "pipe1",
                MODE_PIPE,
                "read x; echo got:$x; echo oops >&2; exit 3",
            )
        };
        let session = bed.start(spec).await;
        let records = replay(&session, 1).await;
        assert_dense(&records, 1);
        let mut lines = HashMap::new();
        let mut code = None;
        for record in &records {
            if is(record, Kind::Line) {
                let line: LinePayload = decode(&record.payload).expect("line");
                lines.insert(line.stream, line.text);
            } else if is(record, Kind::Exit) {
                let exit: ExitPayload = decode(&record.payload).expect("exit");
                code = Some(exit.code);
            }
        }
        assert_eq!(lines[&STREAM_STDOUT], b"got:hi");
        assert_eq!(lines[&STREAM_STDERR], b"oops");
        assert_eq!(code, Some(3));
        bed.close().await;
    });
}

#[test]
fn attach_stale_link_ignored() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |_| {});
        let session = bed.start(sh("stale", MODE_PTY, ECHO_FOREVER)).await;
        let newer = attach_as(&session, 1, "a", 2);
        until(|| !newer.records().is_empty()).await;
        let (_, _, stale) = attach_as(&session, 1, "a", 1).finish().await;
        assert!(matches!(stale, Err(AttachError::Stale)), "{stale:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!newer.ended(), "the live attach ended");
        let other = attach_as(&session, 1, "b", 1);
        let (_, _, superseded) = newer.finish().await;
        assert!(matches!(superseded, Err(AttachError::Superseded)));
        other.stop.cancel();
        drop(other.finish().await);
        bed.close().await;
    });
}

#[test]
fn attach_supersede_race() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |_| {});
        let session = bed.start(sh("sup", MODE_PTY, ECHO_FOREVER)).await;
        for round in 0..50 {
            let (a, b) = (attach(&session, 1), attach(&session, 1));
            until(|| a.ended() || b.ended()).await;
            let (loser, winner) = if a.ended() { (a, b) } else { (b, a) };
            let (records, detached, result) = loser.finish().await;
            assert!(matches!(result, Err(AttachError::Superseded)), "{result:?}");
            assert_eq!(detached, "superseded", "round {round}");
            assert_dense(&records, 1);
            until(|| winner.records().len() >= 3).await;
            assert!(!winner.ended(), "round {round}: the winner ended");
            winner.stop.cancel();
            let (records, detached, _) = winner.finish().await;
            assert_eq!(detached, "", "round {round}");
            assert_dense(&records, 1);
        }
        bed.close().await;
    });
}

#[test]
fn attach_delivers_durable_only() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let (fs, gate) = SlowSync::gated();
        let bed = Bed::new(temp.path(), |config| {
            config.journal.fs = std::sync::Arc::new(fs);
        });
        let session = bed.start(sh("dur", MODE_PTY, "echo hello; sleep 30")).await;
        let run = attach(&session, 1);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(run.records().is_empty(), "delivered before the sync");
        gate.open();
        until(|| output(&run.records()).contains("hello")).await;
        run.stop.cancel();
        drop(run.finish().await);
        bed.close().await;
    });
}

#[test]
fn attach_retention_gap_repaint() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |config| {
            config.journal.segment_size = 16 << 10;
            config.journal.output_retain = 64 << 10;
            config.tail_bytes = 32 << 10;
        });
        let script = "sleep 0.3; head -c 600000 /dev/zero | tr '\\0' x";
        let session = bed.start(sh("ret", MODE_PTY, script)).await;
        let hook = bed.manager.append_hook("ret", b"{\"n\":1}".to_vec(), None);
        hook.await.expect("hook");
        within(session.done().cancelled()).await;
        let records = replay(&session, 1).await;
        let (mut gap, mut hooks, mut bytes, mut last) = (None, 0, 0, 0);
        for record in &records {
            assert!(record.seq > last, "{} after {last}", record.seq);
            last = record.seq;
            if is(record, Kind::Gap) {
                let found = decode_gap(&record.payload).expect("gap");
                assert_eq!(found.reason, GapReason::Retention);
                assert!(gap.replace(found).is_none(), "two gaps");
            } else if is(record, Kind::Hook) {
                hooks += 1;
            } else if is(record, Kind::Output) {
                assert!(gap.is_some_and(|gap| record.seq > gap.to));
                bytes += record.payload.len();
            }
        }
        assert!(gap.is_some() && hooks == 1, "{gap:?}, {hooks} hooks");
        assert!(bytes > 0 && bytes <= 32 << 10, "{bytes} output bytes");
        bed.close().await;
    });
}

#[test]
fn spawn_idempotent_and_conflict() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |_| {});
        let spec = sh("idem", MODE_PTY, "sleep 30");
        let spawns: Vec<_> = (0..16)
            .map(|_| {
                let (manager, spec) = (bed.manager.clone(), spec.clone());
                tokio::spawn(async move { manager.create(spec).await.expect("spawn").1 })
            })
            .collect();
        let mut created = 0;
        for spawn in spawns {
            created += usize::from(within(spawn).await.expect("task"));
        }
        assert_eq!((created, bed.manager.live()), (1, 1));
        let other = sh("idem", MODE_PTY, "sleep 31");
        assert!(matches!(
            bed.manager.create(other).await,
            Err(Error::SpecConflict)
        ));
        bed.close().await;
    });
}

#[test]
fn input_resize_ack_remove() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |_| {});
        let script = "read x; stty size; echo got:$x";
        let session = bed.start(sh("io", MODE_PTY, script)).await;
        session.resize(100, 30).await.expect("resize");
        assert!(matches!(
            bed.manager.remove("io").await,
            Err(Error::Running)
        ));
        session.queue_input(b"hi\n".to_vec(), false).expect("input");
        let records = replay(&session, 1).await;
        let text = output(&records);
        assert!(
            text.contains("30 100\n") && text.contains("got:hi\n"),
            "{text:?}"
        );
        let resized = records.iter().any(|record| {
            is(record, Kind::Meta)
                && decode::<MetaPayload>(&record.payload)
                    .is_ok_and(|meta| meta.op == META_RESIZE && (meta.cols, meta.rows) == (100, 30))
        });
        assert!(resized);
        let last = records.last().expect("records").seq;
        session.ack(last);
        assert_eq!(session.info().acked, last);
        within(session.done().cancelled()).await;
        assert!(matches!(
            session.queue_input(b"x".to_vec(), false),
            Err(Error::Exited)
        ));
        bed.manager.remove("io").await.expect("remove");
        assert!(fs::metadata(session_dir(temp.path(), "io")).is_err());
        bed.close().await;
    });
}

#[test]
fn queue_input_never_blocks_on_stalled_child() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |_| {});
        let session = bed.start(sh("stall", MODE_PIPE, "sleep 30")).await;
        let backlog = (0..72).find_map(|_| session.queue_input(vec![b'x'; 1 << 20], false).err());
        assert!(matches!(backlog, Some(Error::InputBacklog)), "{backlog:?}");
        bed.close().await;
    });
}

#[test]
fn child_gets_daemon_state_dir() {
    test(async || {
        let temp = tempdir().expect("temp dir");
        let bed = Bed::new(temp.path(), |_| {});
        let script = "echo state=$KIRA_RUNNER_STATE";
        let session = bed.start(sh("env", MODE_PTY, script)).await;
        let text = output(&replay(&session, 1).await);
        let want = format!("state={}\n", temp.path().display());
        assert!(text.contains(&want), "{text:?}");
        bed.close().await;
    });
}
