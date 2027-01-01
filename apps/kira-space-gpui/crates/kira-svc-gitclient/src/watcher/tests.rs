use std::fs;
use std::process::Command;

use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout, timeout_at};

use super::*;

fn folders(git: &str) -> Folders {
    Folders::new(Path::new("/repo/.git"), Path::new(git))
}

#[test]
fn changed_paths_raise_their_signal() {
    use Signal::{RefsChanged as Refs, WorktreeChanged as Tree};
    let main = [
        ("refs/heads/main", Some(Refs)),
        ("refs/heads/feature/x", Some(Refs)),
        ("refs/heads/main.lock", Some(Refs)),
        ("packed-refs", Some(Refs)),
        ("HEAD", Some(Refs)),
        ("MERGE_HEAD", Some(Refs)),
        ("sequencer", Some(Refs)),
        ("index", Some(Tree)),
        ("sequencer/todo", None),
        ("objects/ab/cdef0123456789", None),
        ("COMMIT_EDITMSG", None),
        ("worktrees/other/HEAD", Some(Refs)),
        ("worktrees/other/gitdir", Some(Refs)),
        ("worktrees/other", Some(Refs)),
        ("reftable/tables.list", Some(Refs)),
        ("reftable", Some(Refs)),
        ("worktrees/other/reftable/tables.list", Some(Refs)),
        ("config", Some(Refs)),
        ("config.lock", Some(Refs)),
    ];
    let linked = [
        ("worktrees/feature/HEAD", Some(Refs)),
        ("worktrees/feature/MERGE_HEAD", Some(Refs)),
        ("worktrees/feature/index", Some(Tree)),
        ("packed-refs", Some(Refs)),
        ("refs/heads/main", Some(Refs)),
    ];
    for (git, cases) in [
        ("/repo/.git", &main[..]),
        ("/repo/.git/worktrees/feature", &linked[..]),
    ] {
        let folders = folders(git);
        for (path, want) in cases {
            let got = folders.classify(&Path::new("/repo/.git").join(path));
            assert_eq!(got, *want, "{git}: {path}");
        }
    }
}

/// FSEvents reports the decomposed form of a path on some filesystems.
#[test]
fn a_decomposed_event_path_matches_composed_folders() {
    let common = Path::new("/repo/caf\u{e9}/.git");
    let folders = Folders::new(common, common);
    let event = Path::new("/repo/cafe\u{301}/.git");
    assert_eq!(
        folders.classify(&event.join("refs/heads/main")),
        Some(Signal::RefsChanged)
    );
    assert_eq!(
        folders.classify(&event.join("index")),
        Some(Signal::WorktreeChanged)
    );
}

#[test]
fn a_lock_suffix_is_cut() {
    assert_eq!(strip_lock(b"main.lock"), b"main");
    assert_eq!(strip_lock(b"main"), b"main");
}

#[test]
fn a_rescan_raises_both_signals() {
    let rescan = Event {
        rescan: true,
        ..Event::default()
    };
    assert_eq!(folders("/repo/.git").marks(&rescan), (true, true));
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git");
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout)
        .expect("utf-8")
        .trim()
        .to_owned()
}

struct Watched {
    _temp: tempfile::TempDir,
    root: PathBuf,
    repo: PathBuf,
    signals: mpsc::Receiver<Signal>,
    running: JoinHandle<()>,
}

/// A repository with one commit, watched through `spelled`, a path to the temp folder.
fn watched(spelled: impl FnOnce(&Path) -> PathBuf) -> Watched {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().canonicalize().expect("canonical");
    let real = root.join("repo");
    fs::create_dir(&real).expect("dir");
    git(&real, &["init", "-q", "-b", "main"]);
    git(&real, &["commit", "-q", "--allow-empty", "-m", "first"]);
    let repo = spelled(&root);
    let common = repo.join(".git");
    let (signals, follow) = watch(&common, &common).expect("watch");
    Watched {
        _temp: temp,
        root,
        repo,
        signals,
        running: tokio::spawn(follow),
    }
}

fn plain() -> Watched {
    watched(|root| root.join("repo"))
}

impl Watched {
    async fn await_signal(&mut self, want: Signal) {
        let seen = async { while self.signals.recv().await.expect("watching") != want {} };
        timeout(Duration::from_secs(5), seen)
            .await
            .unwrap_or_else(|_| panic!("no {want:?}"));
    }

    /// Takes the signals still coming, so the next wait sees a fresh one.
    async fn drain(&mut self) {
        let quiet = Duration::from_millis(300);
        while timeout(quiet, self.signals.recv()).await.is_ok() {}
    }

    fn worktree(&self, name: &str) -> String {
        self.root.join(name).display().to_string()
    }
}

#[tokio::test]
async fn a_commit_raises_refs_changed() {
    let mut w = plain();
    git(&w.repo, &["commit", "-q", "--allow-empty", "-m", "second"]);
    w.await_signal(Signal::RefsChanged).await;
}

#[tokio::test]
async fn an_add_raises_worktree_changed() {
    let mut w = plain();
    fs::write(w.repo.join("new-file.txt"), "x").expect("write");
    git(&w.repo, &["add", "new-file.txt"]);
    w.await_signal(Signal::WorktreeChanged).await;
}

#[tokio::test]
async fn a_worktree_add_raises_refs_changed() {
    let mut w = plain();
    let path = w.worktree("wt1");
    git(&w.repo, &["worktree", "add", "-q", "--detach", &path]);
    w.await_signal(Signal::RefsChanged).await;
}

#[tokio::test]
async fn a_second_worktree_add_is_seen_too() {
    let mut w = plain();
    for name in ["wt1", "wt2"] {
        let path = w.worktree(name);
        git(&w.repo, &["worktree", "add", "-q", "--detach", &path]);
        w.await_signal(Signal::RefsChanged).await;
        w.drain().await;
    }
}

#[tokio::test]
async fn a_head_change_in_a_linked_worktree_raises_refs_changed() {
    let mut w = plain();
    let path = w.worktree("wt1");
    git(
        &w.repo,
        &["worktree", "add", "-q", "-b", "linked-head", &path],
    );
    w.await_signal(Signal::RefsChanged).await;
    w.drain().await;
    git(Path::new(&path), &["checkout", "-q", "--detach"]);
    w.await_signal(Signal::RefsChanged).await;
}

#[tokio::test]
async fn a_burst_of_writes_is_coalesced() {
    let mut w = plain();
    let count = 20;
    for i in 0..count {
        git(&w.repo, &["branch", &format!("burst-{i}")]);
    }
    let ends = Instant::now() + Duration::from_secs(2);
    let mut got = 0;
    while let Ok(Some(_)) = timeout_at(ends, w.signals.recv()).await {
        got += 1;
    }
    assert!(
        (1..count).contains(&got),
        "{got} signals for {count} writes"
    );
}

#[tokio::test]
async fn a_new_ref_namespace_is_seen_on_the_next_update_too() {
    let mut w = plain();
    git(&w.repo, &["branch", "feature/new"]);
    w.await_signal(Signal::RefsChanged).await;
    w.drain().await;
    git(&w.repo, &["branch", "-f", "feature/new", "HEAD"]);
    w.await_signal(Signal::RefsChanged).await;
}

#[tokio::test]
async fn closing_the_receiver_ends_the_watch() {
    let w = plain();
    drop(w.signals);
    timeout(Duration::from_secs(5), w.running)
        .await
        .expect("ended")
        .expect("no panic");
}

#[tokio::test]
async fn a_symlinked_repository_still_classifies() {
    let mut w = watched(|root| {
        std::os::unix::fs::symlink(root, root.join("link")).expect("symlink");
        root.join("link/repo")
    });
    git(
        &w.repo,
        &["commit", "-q", "--allow-empty", "-m", "through a link"],
    );
    w.await_signal(Signal::RefsChanged).await;
}
