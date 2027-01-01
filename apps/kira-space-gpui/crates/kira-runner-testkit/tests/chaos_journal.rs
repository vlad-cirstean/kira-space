//! Disk faults under the journal, alone and under a live daemon.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/daemon.rs"]
mod daemon;
#[cfg(test)]
#[path = "common/link.rs"]
mod link;
#[cfg(test)]
#[path = "common/client.rs"]
mod running;

#[cfg(test)]
mod cases {
    use std::fs::OpenOptions;
    use std::io::Write as _;
    use std::os::unix::fs::FileExt as _;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    use fastrand::Rng;
    use kira_runner_journal::{Kind, Session, SessionOptions};
    use kira_runner_testkit::client::{MemStore, client, hooks, unix, wait_for};
    use kira_runner_testkit::disk::ChaosFs;
    use kira_runner_testkit::hooks::body;
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::scenario::{
        Driven, LIMIT, LINES, finished, peer_options, start, subsequence_miss, wait_info,
    };
    use kira_runner_testkit::seeds::{self, Replay};
    use tokio::time::sleep;

    use super::common::case;
    use super::running::{Running, run};
    use super::{daemon, link};

    fn desktop(state: &Path) -> Running {
        run(client(
            Arc::new(unix(state)),
            Arc::new(MemStore::default()),
            |_| {},
        ))
    }

    /// Torn writes, partial writes and failed syncs: every record whose append returned success is
    /// recovered exactly once and in order, and no record without a failed sync behind it is added.
    #[test]
    fn chaos_journal_faults() {
        for seed in seeds::seeds(usize::MAX).expect("seeds") {
            let _replay = Replay {
                test: "chaos_journal_faults",
                seed,
            };
            journal_faults(seed);
        }
    }

    fn options(fs: Option<&ChaosFs>) -> SessionOptions {
        let mut options = SessionOptions {
            segment_size: 2 << 10,
            output_retain: 0,
            sync_interval: None,
            ..SessionOptions::default()
        };
        if let Some(fs) = fs {
            options.fs = Arc::new(fs.clone());
        }
        options
    }

    fn journal_faults(seed: u64) {
        let temp = tempfile::tempdir().expect("temp dir");
        let dir = temp.path().join("j");
        let mut rng = seeds::rng(seed);
        let fs = ChaosFs::new(seed);
        fs.chaos(0.08, 0.08);
        let journal = Session::open(&dir, options(Some(&fs))).expect("open");
        let kinds = [Kind::Output, Kind::Line, Kind::Hook];
        let mut acked = Vec::new();
        for i in 0..300 {
            let payload = format!("payload-{i}").into_bytes();
            let kind = kinds[rng.usize(0..kinds.len())];
            if journal.append(kind, &payload).is_ok() {
                acked.push(payload);
            }
        }
        fs.chaos(0.0, 0.0);
        journal.close().ok();
        let counts = fs.counts();
        assert!(counts.torn + counts.sync_failed > 0, "no fault injected");

        let recovered = Session::open(&dir, options(None)).expect("recover");
        let mut reader = recovered.read(1).expect("read");
        let mut got = Vec::new();
        let mut last = 0;
        while let Some(record) = reader.next_record().expect("next") {
            assert_eq!(record.seq, last + 1, "seq after {last}");
            last = record.seq;
            if record.kind != Kind::Gap {
                got.push(record.payload);
            }
        }
        // A sync that fails after a good write leaves the record in the journal although the append
        // failed, so `acked` is an in-order subsequence of what recovered.
        let mut left = got.iter();
        for (i, want) in acked.iter().enumerate() {
            assert!(
                left.any(|record| record == want),
                "acked record {i} of {} missing or out of order; recovered {}",
                acked.len(),
                got.len()
            );
        }
        assert!(
            got.len() as u64 <= acked.len() as u64 + counts.sync_failed,
            "recovered {} records, {} acked and {} failed syncs",
            got.len(),
            acked.len(),
            counts.sync_failed
        );
    }

    /// Journal write faults under a live daemon: whatever the agent output loses, no seq repeats
    /// or reorders, every hook the daemon acknowledged reaches the desktop once, and the session
    /// still ends.
    #[test]
    fn chaos_journal_daemon() {
        case(async {
            seeds::each("chaos_journal_daemon", usize::MAX, async |seed, _| {
                let dir = tempfile::tempdir().expect("dir");
                let mut options = peer_options();
                options.disk = Some(kira_runner_testkit::program::DiskFaults {
                    seed,
                    tear: 0.0,
                    sync: 0.0,
                });
                let mut daemon = daemon::start(dir.path(), options).await;
                let clean = link::open(dir.path()).await;
                let posts = hooks((*clean).clone()).await.unwrap();
                let c = desktop(dir.path());
                let started = start(&c, dir.path(), "s1", 6).await.unwrap();
                daemon.chaos(0.03, 0.03).await.unwrap();
                let driven = started.finish(&c, &posts, 6, false).await.unwrap();
                assert!(
                    driven.session.error().is_none(),
                    "{:?}",
                    driven.session.error()
                );
                driven.ledger.check(false).unwrap();
                let acked: Vec<Vec<u8>> = posts
                    .acked("s1")
                    .into_iter()
                    .map(String::into_bytes)
                    .collect();
                let applied = driven.ledger.texts(Kind::Hook);
                assert_eq!(
                    subsequence_miss(&acked, &applied),
                    None,
                    "an acknowledged hook was not applied"
                );
                // The close of a daemon whose syncs still fail reports the failure.
                daemon.chaos(0.0, 0.0).await.unwrap();
                drop(posts);
                c.close().await;
                clean.close().await;
                daemon.close().await;
            })
            .await
            .unwrap();
        });
    }

    /// A full disk pauses the agent instead of losing output: the child blocks on its write, the
    /// session reports paused, and once space returns every line arrives in order with no hole.
    #[test]
    fn chaos_full_disk() {
        case(async {
            seeds::each("chaos_full_disk", usize::MAX, async |seed, mut rng| {
                let dir = tempfile::tempdir().expect("dir");
                let mut options = peer_options();
                options.retry_initial_ms = 2;
                options.retry_max_ms = 10;
                options.disk = Some(kira_runner_testkit::program::DiskFaults {
                    seed,
                    tear: 0.0,
                    sync: 0.0,
                });
                let mut daemon = daemon::start(dir.path(), options).await;
                let clean = link::open(dir.path()).await;
                let posts = hooks((*clean).clone()).await.unwrap();
                let c = desktop(dir.path());
                // Below the journal bytes the lines write.
                daemon.fill(60 + rng.u64(0..300)).await.unwrap();
                let started = start(&c, dir.path(), "s1", 1).await.unwrap();
                let ledger = Arc::new(Ledger::default());
                let session = c.open("s1", ledger.clone()).await.unwrap();
                let paused = wait_info(&clean, "s1", "the pause", |info| info.paused)
                    .await
                    .unwrap();
                sleep(Duration::from_millis(60)).await;
                let later = wait_info(&clean, "s1", "the pause", |_| true)
                    .await
                    .unwrap();
                assert_eq!(
                    later.last_seq, paused.last_seq,
                    "the journal grew while full"
                );

                // The post waits inside the daemon until space returns. Heal once the daemon holds
                // it: a hook that arrives after the child ended is refused.
                let sent = body("s1", 0);
                let (posted, ()) = tokio::join!(posts.post("s1", &sent), async {
                    let mut hooks_seen = 0;
                    while hooks_seen == 0 {
                        sleep(Duration::from_millis(5)).await;
                        hooks_seen = daemon.counts().await.unwrap().hooks;
                    }
                    daemon.heal().await.unwrap();
                });
                posted.unwrap();
                started.release().unwrap();
                finished(&session, LIMIT).await.unwrap();
                let driven = Driven { ledger, session };
                driven.verify(&posts, LINES).unwrap();
                assert!(
                    daemon.counts().await.unwrap().full > 0,
                    "the disk never filled"
                );
                drop(posts);
                c.close().await;
                clean.close().await;
                daemon.close().await;
            })
            .await
            .unwrap();
        });
    }

    /// The segments of the first of `dirs` that has any, oldest first.
    fn newest_segment(dirs: &[PathBuf]) -> Option<PathBuf> {
        dirs.iter().find_map(|dir| {
            let mut segments: Vec<PathBuf> = std::fs::read_dir(dir)
                .ok()?
                .filter_map(|entry| Some(entry.ok()?.path()))
                .filter(|path| path.extension().is_some_and(|ext| ext == "seg"))
                .collect();
            segments.sort();
            segments.pop()
        })
    }

    /// Cuts or garbles the end of the newest segment.
    fn tear_tail(rng: &mut Rng, journal: &Path) {
        let dirs = [journal.join("output"), journal.join("events")];
        let path = newest_segment(&dirs).expect("a segment");
        let size = std::fs::metadata(&path).unwrap().len();
        assert!(size >= 8, "segment of {size} bytes");
        let within = 1 + rng.u64(0..(size - 1).min(40));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        match rng.u8(0..3) {
            // Cut mid-record.
            0 => file.set_len(size - within).unwrap(),
            // Garbage after the last record.
            1 => {
                let junk: Vec<u8> = (0..rng.usize(1..=30)).map(|_| rng.u8(..)).collect();
                let mut file = OpenOptions::new().append(true).open(&path).unwrap();
                file.write_all(&junk).unwrap();
            }
            // A flipped byte near the end.
            _ => {
                let mut byte = [0];
                file.read_exact_at(&mut byte, size - within).unwrap();
                file.write_all_at(&[byte[0] ^ 0xff], size - within).unwrap();
            }
        }
    }

    /// Starts a daemon on `state`, reads `s1` from seq 1 through a fresh client and stops the
    /// daemon. The line texts.
    async fn replay_after_restart(state: &Path) -> Vec<Vec<u8>> {
        let daemon = daemon::start(state, peer_options()).await;
        let c = desktop(state);
        let ledger = Arc::new(Ledger::default());
        let session = c.open("s1", ledger.clone()).await.unwrap();
        finished(&session, LIMIT).await.unwrap();
        let entries = ledger.entries();
        assert!(
            entries.windows(2).all(|pair| pair[0].seq < pair[1].seq),
            "seqs repeat"
        );
        // Junk behind the exit record reads as corruption, which recovery marks with a gap.
        let tail: Vec<Kind> = entries
            .iter()
            .skip_while(|entry| entry.kind != Kind::Exit)
            .skip(1)
            .map(|entry| entry.kind)
            .collect();
        assert!(
            matches!(tail.as_slice(), [] | [Kind::Gap]),
            "after the exit: {tail:?}"
        );
        c.close().await;
        daemon.close().await;
        ledger.texts(Kind::Line)
    }

    /// A torn tail on the journal of a stopped daemon is cut on restart: what the desktop reads
    /// afterwards is an exact prefix of what was written, and a second restart changes nothing.
    #[test]
    fn chaos_torn_tail() {
        case(async {
            seeds::each("chaos_torn_tail", usize::MAX, async |_, mut rng| {
                let dir = tempfile::tempdir().expect("dir");
                let daemon = daemon::start(dir.path(), peer_options()).await;
                let c = desktop(dir.path());
                start(&c, dir.path(), "s1", 0).await.unwrap();
                let ledger = Arc::new(Ledger::default());
                let session = c.open("s1", ledger.clone()).await.unwrap();
                finished(&session, LIMIT).await.unwrap();
                assert!(session.error().is_none(), "{:?}", session.error());
                wait_for(LIMIT, "the exit", || !ledger.exits().is_empty())
                    .await
                    .unwrap();
                let full = ledger.texts(Kind::Line);
                c.close().await;
                daemon.close().await;
                tear_tail(&mut rng, &dir.path().join("journal").join("s1"));
                let first = replay_after_restart(dir.path()).await;
                let second = replay_after_restart(dir.path()).await;
                assert_eq!(first, second, "recovery is not idempotent");
                assert!(
                    full.starts_with(&first),
                    "recovered {} lines are no prefix of {}",
                    first.len(),
                    full.len()
                );
            })
            .await
            .unwrap();
        });
    }
}
