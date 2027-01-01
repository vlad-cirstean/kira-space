use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{Op, Scope, SkipDir};
use crate::watch::source::Folders;
use crate::{Service, TempDir};

#[derive(Default)]
struct Recorded {
    added: HashMap<PathBuf, usize>,
    removed: Vec<PathBuf>,
}

impl Folders for Recorded {
    fn add(&mut self, dir: &Path) -> io::Result<()> {
        *self.added.entry(dir.to_path_buf()).or_default() += 1;
        Ok(())
    }

    fn remove(&mut self, dir: &Path) {
        self.removed.push(dir.to_path_buf());
    }
}

struct Fixture {
    _temp: TempDir,
    scope: Scope,
    folders: Recorded,
}

impl Fixture {
    fn new(max_depth: Option<usize>, skip: Option<SkipDir>, dirs: &[&str]) -> Self {
        let temp = Service::host().temp_dir(None, "kira-scope-*").unwrap();
        for dir in dirs {
            fs::create_dir_all(temp.path().join(dir)).unwrap();
        }
        let mut scope = Scope::new(&[temp.path().to_path_buf()], max_depth, skip).unwrap();
        let mut folders = Recorded::default();
        scope.walk_all(&mut folders).unwrap();
        Self {
            _temp: temp,
            scope,
            folders,
        }
    }

    /// As the system reports it, links resolved.
    fn path(&self, rel: &str) -> PathBuf {
        self.scope.roots[0].disk.join(rel)
    }

    fn admit(&mut self, rel: &str, op: Op, dir: bool) -> Option<PathBuf> {
        let path = self.path(rel);
        self.scope
            .admit(&path, op, dir, &mut self.folders)
            .map(|event| event.path)
    }

    fn watched(&self) -> Vec<String> {
        let root = &self.scope.roots[0].disk;
        let mut rels: Vec<String> = self
            .folders
            .added
            .keys()
            .map(|dir| dir.strip_prefix(root).unwrap().display().to_string())
            .collect();
        rels.sort();
        rels
    }
}

fn skip_named(name: &'static str) -> Option<SkipDir> {
    Some(Box::new(move |path: &Path| {
        path.file_name().is_some_and(|n| n == name)
    }))
}

#[test]
fn walk_respects_depth_and_skip() {
    let dirs = ["a/b/c", "skip/x", "a/skip/y", "z"];
    let f = Fixture::new(Some(2), skip_named("skip"), &dirs);
    assert_eq!(f.watched(), ["", "a", "a/b", "z"]);
}

#[test]
fn delivery_follows_the_parent() {
    let mut f = Fixture::new(Some(1), skip_named("skip"), &["a", "skip", "a/deep"]);
    for (rel, dir, op, want) in [
        ("f", false, Op::WRITE, true),
        ("a/f", false, Op::WRITE, true),
        ("skip", true, Op::CREATE, true),
        ("skip/f", false, Op::WRITE, false),
        ("a/deep", true, Op::CREATE, true),
        ("a/deep/f", false, Op::WRITE, false),
    ] {
        assert_eq!(f.admit(rel, op, dir).is_some(), want, "{rel}");
    }
}

#[test]
fn a_verdict_holds_until_remove_or_rename() {
    let seen = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&seen);
    let skip: SkipDir = Box::new(move |path: &Path| {
        flag.load(Ordering::SeqCst) && path.file_name().is_some_and(|n| n == "proj")
    });
    let mut f = Fixture::new(None, Some(skip), &["proj/sub"]);
    seen.store(true, Ordering::SeqCst);
    assert!(f.admit("proj/sub/f", Op::WRITE, false).is_some());
    f.folders.removed.clear();
    f.admit("proj", Op::RENAME, true);
    assert_eq!(f.folders.removed.len(), 2, "{:?}", f.folders.removed);
    assert!(f.admit("proj/sub/f", Op::WRITE, false).is_none());
}

#[test]
fn a_new_folder_is_walked_and_a_rescan_rewalks() {
    let mut f = Fixture::new(None, None, &["a"]);
    fs::create_dir_all(f.path("n/m")).unwrap();
    f.admit("n", Op::CREATE, true);
    assert_eq!(f.folders.added.get(&f.path("n")), Some(&1));
    assert_eq!(f.folders.added.get(&f.path("n/m")), Some(&1));
    fs::create_dir_all(f.path("b")).unwrap();
    f.scope.rescan(&mut f.folders);
    assert_eq!(f.folders.added.get(&f.path("b")), Some(&1));
}

#[test]
fn the_deepest_root_wins_and_case_folds_when_asked() {
    let temp = Service::host().temp_dir(None, "kira-scope-*").unwrap();
    let outer = temp.path().to_path_buf();
    let inner = outer.join("sub");
    fs::create_dir_all(&inner).unwrap();
    let mut scope = Scope::new(&[outer, inner.clone()], None, None).unwrap();
    let mut folders = Recorded::default();
    assert_eq!(scope.top_roots().len(), 1);
    let disk = scope.roots[0].disk.clone();
    let event = scope
        .admit(&disk.join("sub/f"), Op::WRITE, false, &mut folders)
        .unwrap();
    assert_eq!(event.path, inner.join("f"));

    let upper = PathBuf::from(disk.display().to_string().to_uppercase());
    scope.fold = true;
    assert!(
        scope
            .admit(&upper.join("g"), Op::WRITE, false, &mut folders)
            .is_some()
    );
    scope.fold = false;
    assert!(
        scope
            .admit(&upper.join("g"), Op::WRITE, false, &mut folders)
            .is_none()
    );
}
