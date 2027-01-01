use std::collections::BTreeMap;

use kira_wire::gitwire_generated::gitwire as wire;
use kira_wire::porcelain::{CommitIdentity, DecorationRef, DecorationRefKind};

use super::*;

fn identity(name: &str, email: &str, timestamp: i64) -> CommitIdentity {
    CommitIdentity {
        name: name.into(),
        email: email.into(),
        timestamp,
    }
}

fn record(sha: &str, parents: &[&str], subject: &str) -> CommitRecord {
    CommitRecord {
        sha: sha.into(),
        parents: parents.iter().map(|&p| p.into()).collect(),
        author: identity("A", "a@x.test", 100),
        committer: identity("C", "c@x.test", 200),
        decoration: Vec::new(),
        subject: subject.into(),
    }
}

const SHA1: &str = "111111111111111111111111111111111111111a";
const SHA2: &str = "222222222222222222222222222222222222222a";
const SHA3: &str = "333333333333333333333333333333333333333a";
const SHA4: &str = "444444444444444444444444444444444444444a";

fn store(records: &[CommitRecord]) -> Result<Store> {
    let mut out = Store::new();
    for r in records {
        out.append(r)?;
    }
    Ok(out)
}

fn chain(subjects: [&str; 3]) -> Result<Store> {
    store(&[
        record(SHA1, &[], subjects[0]),
        record(SHA2, &[SHA1], subjects[1]),
        record(SHA3, &[SHA2, SHA1], subjects[2]),
    ])
}

fn decorated(kind: DecorationRefKind, name: &str) -> DecorationRef {
    DecorationRef {
        kind,
        name: name.into(),
        ..DecorationRef::default()
    }
}

fn main_head() -> DecorationRef {
    DecorationRef {
        is_head: true,
        ..decorated(DecorationRefKind::BRANCH, "main")
    }
}

#[test]
fn pack_slice_mid_store_rebases_parent_offsets_to_zero() -> Result<()> {
    let s = chain(["root", "one parent", "two parents"])?;
    let chunk = s.pack_slice(1, 3, s.dictionary_len());
    assert_eq!(chunk.parent_offsets, [0, 1, 3]);
    assert_eq!(chunk.parent_shas.len(), 3 * 20);
    Ok(())
}

#[test]
fn pack_slice_root_commit_has_empty_parent_range() -> Result<()> {
    let chunk = store(&[record(SHA1, &[], "root")])?.pack_slice(0, 1, 0);
    assert_eq!(chunk.parent_offsets, [0, 0]);
    assert!(chunk.parent_shas.is_empty());
    Ok(())
}

#[test]
fn pack_slice_dictionary_delta_at_current_size() -> Result<()> {
    let s = store(&[record(SHA1, &[], "root")])?;
    let base = s.dictionary_len();
    let chunk = s.pack_slice(0, 1, base);
    assert!(chunk.dictionary.is_empty());
    assert_eq!(chunk.dictionary_base as usize, base);
    Ok(())
}

#[test]
fn pack_slice_dictionary_delta_several_chunks_back() -> Result<()> {
    let mut s = store(&[record(SHA1, &[], "root")])?;
    let base = s.dictionary_len();
    s.append(&record(SHA2, &[SHA1], "second"))?;
    assert!(s.pack_slice(1, 2, base).dictionary.is_empty());
    assert_eq!(s.pack_slice(1, 2, 0).dictionary.len(), base);
    Ok(())
}

#[test]
fn pack_slice_sha_width_bytes_on_empty_store() -> Result<()> {
    let mut s = Store::new();
    assert_eq!(s.pack_slice(0, 0, 0).sha_width_bytes, 0);
    s.append(&record(SHA1, &[], "root"))?;
    assert_eq!(s.pack_slice(0, 1, 0).sha_width_bytes, 20);
    Ok(())
}

#[test]
fn pack_slice_subject_offsets_rebased() -> Result<()> {
    let s = chain(["aaa", "bb", "c"])?;
    let chunk = s.pack_slice(1, 3, s.dictionary_len());
    assert_eq!(chunk.subject_offsets, [0, 2, 3]);
    assert_eq!(chunk.subject_bytes, b"bbc");
    Ok(())
}

#[test]
fn pack_slice_decorations_chunk_relative() -> Result<()> {
    let mut r = record(SHA2, &[SHA1], "decorated");
    r.decoration = vec![main_head()];
    let s = store(&[record(SHA1, &[], "root"), r, record(SHA3, &[SHA2], "third")])?;
    let chunk = s.pack_slice(1, 3, s.dictionary_len());
    assert_eq!(chunk.decorations, [(0, vec![main_head()])]);
    Ok(())
}

#[test]
fn store_clear() -> Result<()> {
    let mut s = store(&[record(SHA1, &[], "root"), record(SHA2, &[SHA1], "two")])?;
    s.clear();
    assert_eq!((s.row_count(), s.sha_width, s.dictionary_len()), (0, 0, 0));
    s.append(&record(SHA4, &[], "fresh"))?;
    assert_eq!(s.row_count(), 1);
    Ok(())
}

#[test]
fn a_malformed_id_is_an_error_and_adds_nothing() -> Result<()> {
    let mut s = store(&[record(SHA1, &[], "root")])?;
    for bad in [record("zz", &[], "x"), record(SHA2, &["11"], "x")] {
        assert!(s.append(&bad).is_err());
    }
    assert_eq!(s.row_count(), 1);
    assert_eq!(s.pack_slice(0, 1, 0).shas.len(), 20);
    assert_eq!(s.dictionary_len(), 4);
    Ok(())
}

#[test]
fn encode_chunk_frame_round_trip() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut r = record(SHA2, &[SHA1], "second");
    r.decoration = vec![main_head(), decorated(DecorationRefKind::STASH, "")];
    let s = store(&[record(SHA1, &[], "root"), r, record(SHA3, &[SHA2], "third")])?;
    let chunk = s.pack_slice(0, 3, 0);
    let bytes = encode_chunk_frame(&chunk);
    assert!(wire::frame_buffer_has_identifier(&bytes));
    let frame = wire::root_as_frame(&bytes)?;
    let got = frame
        .payload_as_packed_commit_chunk()
        .ok_or("not a commit chunk")?;
    assert_eq!((got.from(), got.to()), (0, 3));
    assert_eq!(got.sha_width_bytes(), chunk.sha_width_bytes);
    assert_eq!(got.shas().bytes(), chunk.shas);
    assert_eq!(got.parent_shas().bytes(), chunk.parent_shas);
    assert_eq!(got.subject_bytes().bytes(), chunk.subject_bytes);
    let words = |column: &[u8]| -> Vec<u32> {
        column
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&w| u32::from_le_bytes(w))
            .collect()
    };
    assert_eq!(words(got.parent_offsets().bytes()), chunk.parent_offsets);
    assert_eq!(words(got.subject_offsets().bytes()), chunk.subject_offsets);
    assert_eq!(words(got.identity_ids().bytes()), chunk.identity_ids);
    assert_eq!(words(got.times().bytes()), chunk.times);
    assert_eq!(got.dictionary_base(), chunk.dictionary_base);
    assert_eq!(
        got.dictionary().iter().collect::<Vec<_>>(),
        chunk.dictionary
    );
    let rows = got.decorations();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.get(0).row(), 1);
    let refs = rows.get(0).refs();
    assert_eq!(refs.len(), 2);
    let main = refs.get(0);
    assert_eq!(
        (main.kind(), main.name(), main.is_head()),
        ("branch", Some("main"), true)
    );
    let stash = refs.get(1);
    assert_eq!((stash.kind(), stash.name()), ("stash", Some("0")));
    Ok(())
}

/// The rows the reference packed into `testdata/pages`.
fn reference_rows(width: usize) -> Result<Store> {
    let id = |digit: &str| format!("{}a", digit.repeat(width - 1));
    let (a, c) = (
        identity("A", "a@x.test", 100),
        identity("C", "c@x.test", 200),
    );
    let b = identity("B\u{e9} \u{2713}", "b@x.test", -5);
    let far = identity("C", "c@x.test", 5_000_000_000);
    let row = |sha: &str,
               parents: &[&str],
               who: (&CommitIdentity, &CommitIdentity),
               subject: &str,
               decoration: Vec<DecorationRef>| CommitRecord {
        sha: id(sha),
        parents: parents.iter().map(|p| id(p)).collect(),
        author: who.0.clone(),
        committer: who.1.clone(),
        decoration,
        subject: subject.into(),
    };
    let mut stash = decorated(DecorationRefKind::STASH, "");
    stash.index = 3;
    let all = vec![
        main_head(),
        decorated(DecorationRefKind::BRANCH, "other"),
        decorated(DecorationRefKind::REMOTE_BRANCH, "origin/main"),
        decorated(DecorationRefKind::TAG, "v1.0"),
        decorated(DecorationRefKind::HEAD, ""),
        stash,
    ];
    store(&[
        row("1", &[], (&a, &c), "root", Vec::new()),
        row("2", &["1"], (&b, &far), "second \u{2713}", all),
        row("3", &["2", "1"], (&a, &c), "", Vec::new()),
        row(
            "4",
            &["3"],
            (&a, &b),
            "four",
            vec![decorated(DecorationRefKind::TAG, "v2")],
        ),
    ])
}

#[test]
fn pages_are_the_reference_bytes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let sha1 = reference_rows(40)?;
    let sha256 = reference_rows(64)?;
    let chunks = BTreeMap::from([
        ("decorations", sha1.pack_slice(0, 4, 0)),
        ("emptyDelta", sha1.pack_slice(0, 4, sha1.dictionary_len())),
        ("midStore", sha1.pack_slice(2, 4, 2)),
        ("noRows", Store::new().pack_slice(0, 0, 0)),
        ("sha256", sha256.pack_slice(0, 4, 0)),
    ]);
    let pages = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/pages");
    for (name, chunk) in chunks {
        let want = std::fs::read(pages.join(format!("{name}.bin")))?;
        assert_eq!(encode_chunk_frame(&chunk), want, "{name}");
    }
    Ok(())
}
