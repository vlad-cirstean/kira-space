use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use proptest::prelude::*;

use super::*;
use crate::OsFs;

fn payload_for(seq: u64) -> Vec<u8> {
    vec![b'a' + (seq % 26) as u8; (seq * 7 % 90) as usize]
}

fn kind_for(seq: u64) -> Kind {
    [Kind::Output, Kind::Line, Kind::Hook][(seq % 3) as usize]
}

fn open(dir: &Path, segment_size: u64) -> (Log, RecoverReport) {
    let options = LogOptions {
        fs: Arc::new(OsFs),
        segment_size,
        retain: 0,
    };
    Log::open(dir.to_owned(), options).unwrap()
}

fn write_log(dir: &Path, count: u64, segment_size: u64) -> Vec<Record> {
    let (log, _) = open(dir, segment_size);
    let records: Vec<Record> = (1..=count)
        .map(|seq| Record {
            kind: kind_for(seq),
            seq,
            payload: payload_for(seq),
        })
        .collect();
    for record in &records {
        log.append(record.kind, record.seq, &record.payload)
            .unwrap();
    }
    log.close().unwrap();
    records
}

fn read_log(log: &Log) -> Vec<Record> {
    let mut reader = log.reader(1, false).unwrap();
    std::iter::from_fn(|| reader.next_record().unwrap()).collect()
}

fn segment_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "seg"))
        .collect();
    files.sort();
    files
}

/// A cut at any byte of the last segment recovers every complete record before it, silently.
#[test]
fn a_torn_tail_recovers_every_whole_record() {
    let base = tempfile::tempdir().unwrap();
    let want = write_log(base.path(), 30, 400);
    let files = segment_files(base.path());
    let (last, earlier) = files.split_last().unwrap();
    let full = fs::read(last).unwrap();
    let first_in_last = Segment::parse(last.file_name().unwrap()).unwrap().named as usize - 1;
    for cut in 0..=full.len() {
        let dir = tempfile::tempdir().unwrap();
        for file in earlier {
            fs::copy(file, dir.path().join(file.file_name().unwrap())).unwrap();
        }
        fs::write(dir.path().join(last.file_name().unwrap()), &full[..cut]).unwrap();
        let (log, report) = open(dir.path(), 400);
        assert!(!report.corrupt, "cut {cut}: torn tail reported corrupt");
        let got = read_log(&log);
        assert!(
            got.len() >= first_in_last,
            "cut {cut}: {} records",
            got.len()
        );
        assert_eq!(got, want[..got.len()], "cut {cut}");
        // Appending after recovery goes on from the last number and survives another one.
        let next = log.last_seq() + 1;
        log.append(Kind::Meta, next, b"x").unwrap();
        log.close().unwrap();
        let (again, second) = open(dir.path(), 400);
        assert_eq!(second, RecoverReport::default(), "cut {cut}");
        assert_eq!(again.last_seq(), next, "cut {cut}");
    }
}

const SEGMENT: u64 = 300;
const COUNT: u64 = 40;

/// Cuts or flips bytes as `ops` say, four bytes an operation: segment, offset (2), and mode.
fn damage(files: &[PathBuf], ops: &[u8]) {
    for op in ops.chunks_exact(4) {
        let &[file, high, low, mode] = op else {
            continue;
        };
        let path = &files[usize::from(file) % files.len()];
        let mut bytes = fs::read(path).unwrap();
        let offset = usize::from(high) << 8 | usize::from(low);
        if mode & 1 == 0 {
            bytes.truncate(offset % (bytes.len() + 1));
        } else if !bytes.is_empty() {
            let at = offset % bytes.len();
            bytes[at] ^= mode | 1;
        }
        fs::write(path, bytes).unwrap();
    }
}

/// Recovered records are the written ones, in order. Without corruption they are an exact
/// prefix, and a second recovery changes nothing.
fn recovers(ops: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let want = write_log(dir.path(), COUNT, SEGMENT);
    let files = segment_files(dir.path());
    // The records before the first damaged segment.
    let before: Vec<Vec<u8>> = files.iter().map(|file| fs::read(file).unwrap()).collect();
    damage(&files, ops);
    let intact = files
        .iter()
        .zip(&before)
        .take_while(|(file, bytes)| fs::read(file).unwrap() == **bytes)
        .count();
    let kept = match files.get(intact) {
        Some(file) => Segment::parse(file.file_name().unwrap()).unwrap().named - 1,
        None => COUNT,
    };
    let (log, report) = open(dir.path(), SEGMENT);
    let got = read_log(&log);
    assert!(got.len() as u64 >= kept, "lost a record before the damage");
    let mut previous = 0;
    for (index, record) in got.iter().enumerate() {
        assert!(record.seq > previous && record.seq <= COUNT);
        assert_eq!(*record, want[record.seq as usize - 1]);
        if !report.corrupt {
            assert_eq!(record.seq, index as u64 + 1);
        }
        previous = record.seq;
    }
    log.close().unwrap();
    let (again, second) = open(dir.path(), SEGMENT);
    assert_eq!(second, RecoverReport::default());
    assert_eq!(read_log(&again), got);
}

#[test]
fn recovers_from_the_fuzz_finding() {
    recovers(b"1A'01Y10");
}

proptest! {
    #[test]
    fn recovery_keeps_what_was_written(ops in proptest::collection::vec(any::<u8>(), 0..24)) {
        recovers(&ops);
    }
}
