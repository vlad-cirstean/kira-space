#[cfg(test)]
mod common;

#[cfg(test)]
mod cases {
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::common::{DiskFs, no_syncer, read_from};
    use kira_runner_journal::{
        Cancel, Error, GapReason, Kind, Record, Session, SessionOptions, decode_gap,
    };

    fn open(dir: &Path, options: SessionOptions) -> Session {
        Session::open(dir, options).unwrap()
    }

    fn assert_ordered(records: &[Record]) {
        assert!(records.windows(2).all(|pair| pair[0].seq < pair[1].seq));
    }

    /// A bad record that is not at the tail ends its segment there; later segments stay readable
    /// and the session announces the loss with a corrupt gap.
    #[test]
    fn mid_corruption_ends_one_segment_and_announces_it() {
        let dir = tempfile::tempdir().unwrap();
        let session = open(dir.path(), no_syncer(300));
        for _ in 0..40 {
            session.append(Kind::Hook, &[b'h'; 30]).unwrap();
        }
        session.close().unwrap();
        let mut files: Vec<_> = std::fs::read_dir(dir.path().join("events"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        assert!(
            files.len() >= 4,
            "want several segments, got {}",
            files.len()
        );
        let mut bytes = std::fs::read(&files[1]).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        std::fs::write(&files[1], bytes).unwrap();

        let session = open(dir.path(), no_syncer(300));
        assert!(session.recovery().events.corrupt);
        assert!(!session.recovery().output.corrupt);
        let records = read_from(&session, 1);
        assert_ordered(&records);
        let gaps: Vec<_> = records.iter().filter(|r| r.kind == Kind::Gap).collect();
        assert_eq!(gaps.len(), 1);
        assert_eq!(
            decode_gap(&gaps[0].payload).unwrap().reason,
            GapReason::Corrupt
        );
        assert_eq!(records.last().unwrap().seq, 41);
        assert!(
            (20..41).contains(&records.len()),
            "{} survived",
            records.len()
        );
    }

    /// Retention drops only output. Events stay, the order holds, and the loss is announced once,
    /// numbered as the newest lost output record, across a restart too.
    #[test]
    fn retention_keeps_events() {
        const TOTAL: u64 = 200;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal");
        let options = SessionOptions {
            output_retain: 2048,
            ..no_syncer(512)
        };
        let session = open(&path, options.clone());
        for seq in 1..=TOTAL {
            if seq % 10 == 0 {
                session.append(Kind::Hook, b"hook").unwrap();
            } else {
                session.append(Kind::Output, &[b'o'; 100]).unwrap();
            }
        }
        let check = |session: &Session| {
            assert_eq!(session.last_seq(), TOTAL);
            let records = read_from(session, 1);
            assert_ordered(&records);
            let hooks = records.iter().filter(|r| r.kind == Kind::Hook).count() as u64;
            assert_eq!(hooks, TOTAL / 10);
            let mut gaps = records.iter().filter(|r| r.kind == Kind::Gap);
            let record = gaps.next().unwrap();
            assert!(gaps.next().is_none(), "two gaps");
            let gap = decode_gap(&record.payload).unwrap();
            assert_eq!((gap.reason, record.seq), (GapReason::Retention, gap.to));
            let output: usize = records
                .iter()
                .filter(|r| r.kind == Kind::Output)
                .map(|r| r.payload.len())
                .sum();
            assert!(output >= 1500, "output kept {output}");
            let seen: BTreeSet<u64> = records.iter().map(|r| r.seq).collect();
            for seq in (1..=TOTAL).filter(|seq| !seen.contains(seq)) {
                assert!(
                    (gap.from..=gap.to).contains(&seq) && seq % 10 != 0,
                    "lost {seq}"
                );
            }
            assert_ne!(read_from(session, gap.to + 1)[0].kind, Kind::Gap);
            gap.to
        };
        let to = check(&session);
        session.close().unwrap();
        let session = open(&path, options);
        assert_eq!(check(&session), to, "the gap moved across a restart");
        session.remove().unwrap();
        assert!(!path.exists());
    }

    /// A full disk blocks the writer without losing the record or leaving half of it behind; a
    /// cancelled wait is announced by a disk gap before the next record.
    #[test]
    fn a_full_disk_pauses_the_writer() {
        let dir = tempfile::tempdir().unwrap();
        let disk = DiskFs::default();
        let full = Arc::clone(&disk.full);
        let (paused, pauses) = mpsc::channel();
        let options = SessionOptions {
            fs: Arc::new(disk),
            retry_initial: Duration::from_millis(2),
            retry_max: Duration::from_millis(10),
            on_pause: Some(Arc::new(move |on| paused.send(on).unwrap())),
            ..no_syncer(0)
        };
        let session = open(dir.path(), options);
        let cancel = Cancel::default();
        session
            .append_wait(Kind::Output, b"first", &cancel)
            .unwrap();
        full.store(true, Ordering::SeqCst);
        thread::scope(|scope| {
            let writer =
                scope.spawn(|| session.append_wait(Kind::Output, b"second record", &cancel));
            assert!(pauses.recv().unwrap(), "want a pause");
            thread::sleep(Duration::from_millis(50));
            assert!(!writer.is_finished(), "returned while the disk is full");
            full.store(false, Ordering::SeqCst);
            writer.join().unwrap().unwrap();
            assert!(!pauses.recv().unwrap(), "want a resume");

            full.store(true, Ordering::SeqCst);
            let writer = scope.spawn(|| session.append_wait(Kind::Output, b"dropped", &cancel));
            assert!(pauses.recv().unwrap());
            cancel.cancel();
            assert!(matches!(writer.join().unwrap(), Err(Error::Cancelled)));
            assert!(!pauses.recv().unwrap());
        });
        full.store(false, Ordering::SeqCst);
        session.append(Kind::Hook, b"after").unwrap();
        let records = read_from(&session, 1);
        let texts: Vec<String> = records
            .iter()
            .map(|record| match record.kind {
                Kind::Gap => {
                    let gap = decode_gap(&record.payload).unwrap();
                    format!("gap:{}:{}", gap.reason, gap.bytes)
                }
                _ => String::from_utf8(record.payload.clone()).unwrap(),
            })
            .collect();
        assert_eq!(texts, ["first", "second record", "gap:disk:7", "after"]);
        assert!(records.iter().map(|r| r.seq).eq(1..=4));
        session.close().unwrap();
        let recovery = open(dir.path(), no_syncer(0)).recovery();
        assert_eq!(
            recovery.output.truncated_bytes, 0,
            "half a record left behind"
        );
        assert_eq!(
            recovery.events.truncated_bytes, 0,
            "half a record left behind"
        );
    }
}
