use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use unicode_normalization::UnicodeNormalization as _;

use super::*;
use crate::TempDir;

fn temp() -> (TempDir, PathBuf) {
    let temp = Service::host().temp_dir(None, "kira-watch-*").unwrap();
    // Resolved, so that the expected spelling matches on macOS, where /var is a link.
    let path = fs::canonicalize(temp.path()).unwrap();
    (temp, path)
}

fn open(roots: &[&Path], max_depth: Option<usize>, skip_dir: Option<SkipDir>) -> Watcher {
    let roots: Vec<PathBuf> = roots.iter().map(|r| r.to_path_buf()).collect();
    let options = Options {
        max_depth,
        skip_dir,
        latency: Duration::ZERO,
    };
    Watcher::open(&roots, options).unwrap()
}

async fn next(watcher: &mut Watcher, what: &str) -> Event {
    tokio::time::timeout(Duration::from_secs(10), watcher.recv())
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
        .unwrap_or_else(|| panic!("closed waiting for {what}"))
}

async fn wait(watcher: &mut Watcher, what: &str, pred: impl Fn(&Event) -> bool) -> Event {
    loop {
        let event = next(watcher, what).await;
        if pred(&event) {
            return event;
        }
    }
}

/// An empty `op` takes any.
fn at(path: &Path, op: Op) -> impl Fn(&Event) -> bool + '_ {
    move |event| event.path == path && (op.is_empty() || event.op.has(op))
}

/// Writes a sentinel in `root` and gives every event before it: the source keeps order, so an
/// absent one never arrived.
async fn collect(watcher: &mut Watcher, root: &Path) -> Vec<Event> {
    static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
    let sentinel = root.join(format!(
        "sentinel-{}",
        SEQUENCE.fetch_add(1, Ordering::SeqCst)
    ));
    fs::write(&sentinel, "x").unwrap();
    let mut seen = Vec::new();
    loop {
        let event = next(watcher, "sentinel").await;
        if event.path == sentinel {
            return seen;
        }
        seen.push(event);
    }
}

#[tokio::test]
async fn file_operations_in_a_root() {
    let (_temp, root) = temp();
    let mut w = open(&[&root], None, None);
    let (a, b) = (root.join("a.txt"), root.join("b.txt"));
    fs::write(&a, "x").unwrap();
    wait(&mut w, "create", at(&a, Op::CREATE | Op::WRITE)).await;
    fs::rename(&a, &b).unwrap();
    let (mut source, mut target) = (false, false);
    while !(source && target) {
        let event = next(&mut w, "rename source and target").await;
        source |= at(&a, Op::RENAME | Op::REMOVE)(&event);
        target |= event.path == b;
    }
    fs::remove_file(&b).unwrap();
    wait(&mut w, "remove", at(&b, Op::REMOVE)).await;
}

#[tokio::test]
async fn a_new_folder_within_depth_is_watched() {
    let (_temp, root) = temp();
    let mut w = open(&[&root], Some(3), None);
    let (top, deep) = (root.join("a"), root.join("a/b"));
    fs::create_dir_all(&deep).unwrap();
    let event = wait(&mut w, "new folder", at(&top, Op::CREATE)).await;
    assert!(event.dir, "{event:?}");
    let file = deep.join("f");
    fs::write(&file, "x").unwrap();
    wait(&mut w, "file in the new folder", at(&file, Op::default())).await;
    fs::write(&file, "x").unwrap();
    wait(&mut w, "second write", at(&file, Op::WRITE)).await;
}

#[tokio::test]
async fn depth_and_skip_limit_delivery() {
    let (_temp, root) = temp();
    let skip: SkipDir = Box::new(|path: &Path| path.file_name().is_some_and(|n| n == "skip"));
    let mut w = open(&[&root], Some(1), Some(skip));
    let (d1, d2, sk) = (root.join("d1"), root.join("d1/d2"), root.join("skip"));
    for dir in [&d1, &d2, &sk] {
        fs::create_dir_all(dir).unwrap();
        wait(&mut w, "own creation", at(dir, Op::CREATE)).await;
    }
    fs::write(d2.join("f"), "x").unwrap();
    fs::write(sk.join("f"), "x").unwrap();
    for event in collect(&mut w, &root).await {
        assert!(
            event.path != d2.join("f") && event.path != sk.join("f"),
            "{event:?}"
        );
    }
}

#[tokio::test]
async fn a_linked_root_keeps_the_caller_spelling() {
    let (_temp, base) = temp();
    let (real, link) = (base.join("real"), base.join("link"));
    fs::create_dir(&real).unwrap();
    symlink(&real, &link).unwrap();
    let mut w = open(&[&link], None, None);
    fs::write(real.join("f"), "x").unwrap();
    wait(&mut w, "link spelling", at(&link.join("f"), Op::default())).await;
}

#[tokio::test]
async fn nested_roots_count_for_the_deepest() {
    let (_temp, base) = temp();
    let (root, sub, link) = (base.join("r"), base.join("r/sub"), base.join("link"));
    fs::create_dir_all(&sub).unwrap();
    symlink(&sub, &link).unwrap();
    let mut w = open(&[&root, &link], Some(0), None);
    fs::write(sub.join("f"), "x").unwrap();
    wait(
        &mut w,
        "deepest spelling",
        at(&link.join("f"), Op::default()),
    )
    .await;
    for event in collect(&mut w, &root).await {
        assert_ne!(event.path, sub.join("f"), "{event:?}");
    }
}

#[tokio::test]
async fn an_nfd_root_reports_nfc() {
    let (_temp, base) = temp();
    let name = "cafe\u{301}";
    let root = base.join(name);
    fs::create_dir(&root).unwrap();
    let mut w = open(&[&root], None, None);
    fs::write(root.join("f"), "x").unwrap();
    let want = base.join(name.nfc().collect::<String>()).join("f");
    wait(&mut w, "NFC path", at(&want, Op::default())).await;
}

#[test]
fn a_missing_root_and_none_fail() {
    let (_temp, base) = temp();
    let e = Watcher::open(&[base.join("nope")], Options::default())
        .err()
        .unwrap();
    assert!(e.is_not_found(), "{e}");
    let e = Watcher::open(&[], Options::default()).err().unwrap();
    assert_eq!(e.to_string(), "fswatch: no roots");
}

#[tokio::test]
async fn a_removed_root_is_told() {
    let (_temp, base) = temp();
    let root = base.join("r");
    fs::create_dir(&root).unwrap();
    let mut w = open(&[&root], None, None);
    fs::remove_dir_all(&root).unwrap();
    wait(&mut w, "root event or rescan", |e| {
        e.rescan || e.path == root
    })
    .await;
}

#[test]
fn close_is_idempotent_and_never_waits_for_a_reader() {
    let (_temp, root) = temp();
    let mut w = open(&[&root], None, None);
    // More than the buffer holds, with nobody reading.
    for i in 0..1500 {
        fs::write(root.join(format!("f{i}")), "x").unwrap();
    }
    w.close();
    w.close();
    let mut left = 0;
    while w.try_recv().is_some() {
        left += 1;
    }
    assert!(left <= 1024);
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    fn open_descriptors() -> usize {
        fs::read_dir("/dev/fd").unwrap().count()
    }

    /// A stream holds a fixed handful of descriptors, so the bound is what one costs over an
    /// empty root.
    #[tokio::test]
    async fn many_streams_hold_no_descriptor_per_file() {
        const PROBE: usize = 8;
        const STREAMS: usize = 64;
        let start = |files: usize| {
            let (temp, root) = temp();
            for j in 0..files {
                fs::write(root.join(format!("f{j}")), "x").unwrap();
            }
            let watcher = open(&[&root], None, None);
            (temp, root, watcher)
        };
        let before = open_descriptors();
        let _probe: Vec<_> = (0..PROBE).map(|_| start(0)).collect();
        let mid = open_descriptors();
        let each = (mid - before).div_ceil(PROBE);
        let mut streams: Vec<_> = (0..STREAMS).map(|_| start(500)).collect();
        assert!(open_descriptors() - mid <= STREAMS * (each + 1));
        for (_, root, watcher) in &mut streams {
            let new = root.join("new");
            fs::write(&new, "x").unwrap();
            wait(watcher, "event on the stream", at(&new, Op::default())).await;
        }
    }

    #[tokio::test]
    async fn a_root_matches_whatever_the_case() {
        let (_temp, root) = temp();
        let flipped = PathBuf::from(root.display().to_string().to_uppercase());
        // A case-sensitive volume has no such folder.
        if fs::metadata(&flipped).is_err() {
            return;
        }
        let mut w = open(&[&flipped], None, None);
        fs::write(root.join("f"), "x").unwrap();
        wait(
            &mut w,
            "caller spelling",
            at(&flipped.join("f"), Op::default()),
        )
        .await;
    }
}
