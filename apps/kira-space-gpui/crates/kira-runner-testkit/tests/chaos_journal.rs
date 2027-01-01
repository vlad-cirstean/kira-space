//! Disk faults under the journal.

#[cfg(test)]
mod cases {
    use std::sync::Arc;

    use kira_runner_journal::{Kind, Session, SessionOptions};
    use kira_runner_testkit::disk::ChaosFs;
    use kira_runner_testkit::seeds::{self, Replay};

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
}
