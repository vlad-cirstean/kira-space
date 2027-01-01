//! The folders the Go journal recorded, read back and written again.

#[cfg(test)]
mod common;

#[cfg(test)]
mod cases {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use super::common::{DiskFs, no_syncer, read_from};
    use kira_runner_journal::{Cancel, Error, Kind, RecoverReport, Session, SessionOptions};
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
        let records: Vec<Entry> = read_from(&session, 1)
            .into_iter()
            .map(|record| Entry {
                kind: record.kind as u8,
                seq: record.seq,
                payload: record.payload.iter().map(|b| format!("{b:02x}")).collect(),
            })
            .collect();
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
}
