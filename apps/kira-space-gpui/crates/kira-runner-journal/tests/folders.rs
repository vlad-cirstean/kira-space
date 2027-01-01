//! The folders the Go journal recorded, read back and written again, and a folder written here that
//! Go reads.

#[cfg(test)]
mod common;

#[cfg(test)]
#[path = "../../kira-runner-testkit/src/gobuild.rs"]
mod gobuild;

#[cfg(test)]
mod cases {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use super::common::{DiskFs, no_syncer, read_from};
    use super::gobuild;
    use kira_runner_journal::{
        Cancel, Error, Kind, Record, RecoverReport, Session, SessionOptions,
    };
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Op {
        kind: u8,
        byte: u8,
        len: usize,
        #[serde(default)]
        dropped: bool,
    }

    #[derive(Deserialize)]
    struct Damage {
        file: String,
        #[serde(default)]
        cut: usize,
        #[serde(default)]
        flip: usize,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Report {
        truncated_bytes: u64,
        corrupt: bool,
    }

    #[derive(Deserialize, Debug, PartialEq)]
    struct Entry {
        kind: u8,
        seq: u64,
        payload: String,
    }

    #[derive(Deserialize, Debug, PartialEq)]
    struct Listed {
        name: String,
        len: usize,
        crc32c: u32,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Case {
        segment_size: u64,
        output_retain: u64,
        ops: Vec<Op>,
        #[serde(default)]
        damage: Vec<Damage>,
        output: Report,
        events: Report,
        records: Vec<Entry>,
        files: Vec<Listed>,
    }

    fn kind(byte: u8) -> Kind {
        match byte {
            1 => Kind::Output,
            2 => Kind::Line,
            3 => Kind::Hook,
            4 => Kind::Exit,
            5 => Kind::Gap,
            6 => Kind::Meta,
            other => panic!("kind {other}"),
        }
    }

    /// Every file under `dir` by its slash path.
    fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut found = BTreeMap::new();
        for log in fs::read_dir(dir).unwrap() {
            let log = log.unwrap();
            for file in fs::read_dir(log.path()).unwrap() {
                let file = file.unwrap();
                let name = format!(
                    "{}/{}",
                    log.file_name().to_string_lossy(),
                    file.file_name().to_string_lossy()
                );
                found.insert(name, fs::read(file.path()).unwrap());
            }
        }
        found
    }

    fn options(case: &Case) -> SessionOptions {
        SessionOptions {
            output_retain: case.output_retain,
            ..no_syncer(case.segment_size)
        }
    }

    /// Recovering and reading a Go folder gives what Go got, and leaves the files Go left.
    fn reads(case: &Case, recorded: &BTreeMap<String, Vec<u8>>) {
        let dir = tempfile::tempdir().unwrap();
        for (name, bytes) in recorded {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let session = Session::open(dir.path(), options(case)).unwrap();
        let recovery = session.recovery();
        for (got, want) in [
            (recovery.output, &case.output),
            (recovery.events, &case.events),
        ] {
            let want = RecoverReport {
                truncated_bytes: want.truncated_bytes,
                corrupt: want.corrupt,
            };
            assert_eq!(got, want);
        }
        let records = entries(read_from(&session, 1));
        assert_eq!(records, case.records);
        session.close().unwrap();
        let left: Vec<Listed> = files(dir.path())
            .into_iter()
            .map(|(name, bytes)| Listed {
                name,
                len: bytes.len(),
                crc32c: crc32c::crc32c(&bytes),
            })
            .collect();
        assert_eq!(left, case.files);
    }

    /// The same appends and damage give the same bytes as Go's.
    fn writes(case: &Case, recorded: &BTreeMap<String, Vec<u8>>) {
        let dir = tempfile::tempdir().unwrap();
        let disk = DiskFs::default();
        let full = Arc::clone(&disk.full);
        let session = Session::open(
            dir.path(),
            SessionOptions {
                fs: Arc::new(disk),
                ..options(case)
            },
        )
        .unwrap();
        let cancelled = Cancel::default();
        cancelled.cancel();
        for op in &case.ops {
            let payload = vec![op.byte; op.len];
            if op.dropped {
                full.store(true, Ordering::SeqCst);
                let refused = session.append_wait(kind(op.kind), &payload, &cancelled);
                assert!(matches!(refused, Err(Error::Cancelled)));
                full.store(false, Ordering::SeqCst);
            } else {
                session.append(kind(op.kind), &payload).unwrap();
            }
        }
        session.close().unwrap();
        for damage in &case.damage {
            let path = dir.path().join(&damage.file);
            let mut bytes = fs::read(&path).unwrap();
            if damage.cut > 0 {
                bytes.truncate(bytes.len() - damage.cut);
            } else {
                bytes[damage.flip] ^= 0xff;
            }
            fs::write(path, bytes).unwrap();
        }
        let written = files(dir.path());
        assert_eq!(
            written.keys().collect::<Vec<_>>(),
            recorded.keys().collect::<Vec<_>>()
        );
        for (name, bytes) in &written {
            assert_eq!(bytes, &recorded[name], "{name}");
        }
    }

    #[test]
    fn go_folders_read_and_write_equal() {
        let testdata = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata");
        let mut count = 0;
        for entry in fs::read_dir(testdata).unwrap() {
            let folder = entry.unwrap().path();
            println!("case {}", folder.display());
            let text = fs::read_to_string(folder.join("expected.json")).unwrap();
            let case: Case = serde_json::from_str(&text).unwrap();
            let recorded = files(&folder.join("journal"));
            reads(&case, &recorded);
            writes(&case, &recorded);
            count += 1;
        }
        assert_eq!(count, 5);
    }

    const SEGMENT: u64 = 256;
    const RETAIN: u64 = 512;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct GoReport {
        output_corrupt: bool,
        events_corrupt: bool,
        records: Vec<Entry>,
    }

    fn peer(into: &Path) -> PathBuf {
        let out = into.join("muxpeer");
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(gobuild::build("./internal/runner/runnertest/muxpeer", &out))
            .unwrap();
        out
    }

    fn entries(records: Vec<Record>) -> Vec<Entry> {
        records
            .into_iter()
            .map(|record| Entry {
                kind: record.kind as u8,
                seq: record.seq,
                payload: record.payload.iter().map(|b| format!("{b:02x}")).collect(),
            })
            .collect()
    }

    fn retaining() -> SessionOptions {
        SessionOptions {
            output_retain: RETAIN,
            ..no_syncer(SEGMENT)
        }
    }

    /// Several segments, retention, both logs and a torn tail on the event log.
    #[test]
    fn go_reads_and_extends_a_rust_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("session");
        let session = Session::open(&folder, retaining()).unwrap();
        for i in 0..40u8 {
            session.append(Kind::Output, &[i; 60]).unwrap();
            if i % 8 == 0 {
                session.append(Kind::Hook, &[i; 90]).unwrap();
            }
        }
        session.append(Kind::Exit, b"done").unwrap();
        session.close().unwrap();
        // The active segment is the one not yet renamed to `<first>-<last>`.
        let tail = fs::read_dir(folder.join("events"))
            .unwrap()
            .map(|file| file.unwrap().path())
            .find(|path| !path.file_name().unwrap().to_string_lossy().contains('-'))
            .unwrap();
        let mut bytes = fs::read(&tail).unwrap();
        bytes.extend_from_slice(&[200, 1, 2]);
        fs::write(&tail, bytes).unwrap();

        let output = Command::new(peer(dir.path()))
            .arg("-journal")
            .arg(&folder)
            .args(["-segment", &SEGMENT.to_string()])
            .args(["-retain", &RETAIN.to_string()])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let report: GoReport = serde_json::from_slice(&output.stdout).unwrap();
        assert!(!report.output_corrupt && !report.events_corrupt);

        let session = Session::open(&folder, retaining()).unwrap();
        let mut ours = entries(read_from(&session, 1));
        let added = ours.pop().unwrap();
        assert_eq!(report.records, ours);
        assert!(ours.iter().any(|entry| entry.kind == Kind::Gap as u8));
        assert_eq!(added.kind, Kind::Line as u8);
        assert_eq!(added.payload, "66726f6d20676f");
        session.close().unwrap();
    }
}
