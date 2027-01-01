//! Any order of puts, listings, forgets and renames equals a plain map, and no bytes are kept that
//! the index does not know of.

use std::collections::{BTreeMap, BTreeSet};

use kira_runner_proto::message::{FileEntry, FileInfo};
use kira_svc_hosts::offline::{Change, Index};
use proptest::prelude::*;

/// A few names, so that paths collide and nest.
fn rel() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["a", "b", "a.md"]), 1..4)
        .prop_map(|parts| parts.join("/"))
}

#[derive(Clone, Debug)]
enum Op {
    Put(String, u8),
    Note(String, u8, bool),
    List(Vec<(String, u8, bool)>, usize, bool),
    Forget(String),
    Rename(String, String),
}

fn op() -> impl Strategy<Value = Op> {
    let entry = (rel(), 0..3u8, any::<bool>());
    prop_oneof![
        (rel(), 0..3u8).prop_map(|(r, v)| Op::Put(r, v)),
        (rel(), 0..3u8, any::<bool>()).prop_map(|(r, v, d)| Op::Note(r, v, d)),
        (prop::collection::vec(entry, 0..5), 1..4usize, any::<bool>())
            .prop_map(|(e, d, c)| Op::List(e, d, c)),
        rel().prop_map(Op::Forget),
        (rel(), rel()).prop_map(|(a, b)| Op::Rename(a, b)),
    ]
}

/// Version, folder, bytes kept.
type Model = BTreeMap<String, (String, bool, bool)>;

fn info(version: u8, dir: bool) -> FileInfo {
    FileInfo {
        version: version.to_string(),
        dir,
        ..FileInfo::default()
    }
}

fn note(model: &mut Model, rel: &str, version: u8, dir: bool) {
    let version = version.to_string();
    let data = model
        .get(rel)
        .is_some_and(|(v, _, data)| *data && *v == version && !dir);
    model.insert(rel.to_owned(), (version, dir, data));
}

fn within(path: &str, folder: &str) -> bool {
    path == folder || path.starts_with(&format!("{folder}/"))
}

fn apply_model(model: &mut Model, op: &Op) {
    match op {
        Op::Put(rel, v) => {
            model.insert(rel.clone(), (v.to_string(), false, true));
        }
        Op::Note(rel, v, dir) => note(model, rel, *v, *dir),
        Op::List(entries, depth, complete) => {
            for (rel, v, dir) in entries {
                note(model, rel, *v, *dir);
            }
            if *complete {
                let seen: BTreeSet<&String> = entries.iter().map(|(rel, ..)| rel).collect();
                model.retain(|rel, (_, dir, _)| {
                    let parts = rel.split('/').count();
                    seen.contains(rel) || parts > *depth || (*dir && parts < *depth)
                });
            }
        }
        Op::Forget(rel) => model.retain(|path, _| !within(path, rel)),
        Op::Rename(from, to) => {
            if from == to {
                return;
            }
            let old = std::mem::take(model);
            let (moved, kept): (Model, Model) =
                old.into_iter().partition(|(path, _)| within(path, from));
            model.extend(kept.into_iter().filter(|(path, _)| !within(path, to)));
            for (path, value) in moved {
                model.insert(format!("{to}{}", &path[from.len()..]), value);
            }
        }
    }
}

fn apply_index(index: &mut Index, disk: &mut BTreeSet<String>, op: &Op) {
    let changes = match op {
        Op::Put(rel, v) => {
            index.put_file(rel, &info(*v, false));
            disk.insert(rel.clone());
            Vec::new()
        }
        Op::Note(rel, v, dir) => index.put_info(rel, &info(*v, *dir)),
        Op::List(entries, depth, complete) => {
            let entries: Vec<FileEntry> = entries
                .iter()
                .map(|(rel, v, dir)| FileEntry {
                    rel: rel.clone(),
                    version: v.to_string(),
                    dir: *dir,
                    ..FileEntry::default()
                })
                .collect();
            index.apply_list(&entries, *depth, *complete)
        }
        Op::Forget(rel) => index.forget(rel),
        Op::Rename(from, to) => index.rename(from, to),
    };
    for change in changes {
        match change {
            Change::Drop(rel) => disk.retain(|path| !within(path, &rel)),
            Change::Move { from, to } => {
                let moved: Vec<String> = disk
                    .iter()
                    .filter(|path| within(path, &from))
                    .cloned()
                    .collect();
                for path in moved {
                    disk.remove(&path);
                    disk.insert(format!("{to}{}", &path[from.len()..]));
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn equals_a_plain_map(ops in prop::collection::vec(op(), 0..24)) {
        let (mut model, mut index, mut disk) = (Model::new(), Index::default(), BTreeSet::new());
        for op in &ops {
            apply_model(&mut model, op);
            apply_index(&mut index, &mut disk, op);
            let got: Model = index
                .paths()
                .map(|(rel, c)| (rel.to_owned(), (c.version.clone(), c.dir, c.data)))
                .collect();
            prop_assert_eq!(&got, &model, "after {:?}", op);
            for path in &disk {
                prop_assert!(model.get(path).is_some_and(|(.., data)| *data), "{} kept", path);
            }
        }
        let bytes = index.save().expect("save");
        prop_assert_eq!(Index::load(&bytes), index);
    }
}

#[test]
fn a_listing_orders_by_part_and_caps() {
    let mut index = Index::default();
    for rel in ["a.md", "a/x", "b"] {
        index.put_info(rel, &info(1, false));
    }
    index.put_info("a", &info(1, true));
    index.put_info("../out", &info(1, false));
    let listing = index.list(2, 2);
    let rels: Vec<&str> = listing.entries.iter().map(|e| e.rel.as_str()).collect();
    assert_eq!((rels, listing.cut), (vec!["a/x", "a.md"], true));
}
