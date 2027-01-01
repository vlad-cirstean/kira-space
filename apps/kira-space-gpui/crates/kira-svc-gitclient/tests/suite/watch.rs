use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;

use kira_svc_gitclient::{Signal, watch};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};

use crate::support::Sandbox;

struct Watched {
    sandbox: Sandbox,
    repo: PathBuf,
    signals: mpsc::Receiver<Signal>,
    follow: Pin<Box<dyn Future<Output = ()>>>,
}

/// A repository with one commit, watched through the path `spelled` gives.
fn watched(spelled: impl FnOnce(&Sandbox) -> PathBuf) -> Watched {
    let sandbox = Sandbox::new();
    let real = sandbox.init("repo");
    sandbox.git(&real, &["commit", "-q", "--allow-empty", "-m", "first"]);
    let repo = spelled(&sandbox);
    let common = repo.join(".git");
    let (signals, follow) = watch(&common, &common).expect("watch");
    Watched {
        sandbox,
        repo,
        signals,
        follow: Box::pin(follow),
    }
}

fn plain() -> Watched {
    watched(|sandbox| sandbox.path("repo"))
}

impl Watched {
    fn git(&self, dir: &Path, args: &[&str]) {
        self.sandbox.git(dir, args);
    }

    /// The next signal, following the watch meanwhile.
    async fn next(&mut self) -> Signal {
        tokio::select! {
            signal = self.signals.recv() => signal.expect("watching"),
            () = &mut self.follow => panic!("the watch ended"),
        }
    }

    async fn await_signal(&mut self, want: Signal) {
        let seen = async { while self.next().await != want {} };
        timeout(Duration::from_secs(5), seen)
            .await
            .unwrap_or_else(|_| panic!("no {want:?}"));
    }

    /// Takes the signals still coming, so the next wait sees a fresh one.
    async fn drain(&mut self) {
        let quiet = Duration::from_millis(300);
        while timeout(quiet, self.next()).await.is_ok() {}
    }

    fn worktree(&self, name: &str) -> String {
        self.sandbox.path(name).display().to_string()
    }
}

#[tokio::test]
async fn a_commit_raises_refs_changed() {
    let mut w = plain();
    w.git(&w.repo, &["commit", "-q", "--allow-empty", "-m", "second"]);
    w.await_signal(Signal::RefsChanged).await;
}

#[tokio::test]
async fn an_add_raises_worktree_changed() {
    let mut w = plain();
    std::fs::write(w.repo.join("new-file.txt"), "x").expect("write");
    w.git(&w.repo, &["add", "new-file.txt"]);
    w.await_signal(Signal::WorktreeChanged).await;
}

#[tokio::test]
async fn a_worktree_add_raises_refs_changed() {
    let mut w = plain();
    let path = w.worktree("wt1");
    w.git(&w.repo, &["worktree", "add", "-q", "--detach", &path]);
    w.await_signal(Signal::RefsChanged).await;
}

#[tokio::test]
async fn a_second_worktree_add_is_seen_too() {
    let mut w = plain();
    for name in ["wt1", "wt2"] {
        let path = w.worktree(name);
        w.git(&w.repo, &["worktree", "add", "-q", "--detach", &path]);
        w.await_signal(Signal::RefsChanged).await;
        w.drain().await;
    }
}

#[tokio::test]
async fn a_head_change_in_a_linked_worktree_raises_refs_changed() {
    let mut w = plain();
    let path = w.worktree("wt1");
    w.git(
        &w.repo,
        &["worktree", "add", "-q", "-b", "linked-head", &path],
    );
    w.await_signal(Signal::RefsChanged).await;
    w.drain().await;
    w.git(Path::new(&path), &["checkout", "-q", "--detach"]);
    w.await_signal(Signal::RefsChanged).await;
}

#[tokio::test]
async fn a_burst_of_writes_gives_few_signals() {
    let mut w = plain();
    let count = 20;
    for i in 0..count {
        w.git(&w.repo, &["branch", &format!("burst-{i}")]);
    }
    let ends = sleep(Duration::from_secs(2));
    tokio::pin!(ends);
    let mut got = 0;
    loop {
        tokio::select! {
            () = &mut ends => break,
            _ = w.next() => got += 1,
        }
    }
    assert!(
        (1..count).contains(&got),
        "{got} signals for {count} writes"
    );
}

#[tokio::test]
async fn a_new_ref_namespace_is_seen_on_the_next_update_too() {
    let mut w = plain();
    w.git(&w.repo, &["branch", "feature/new"]);
    w.await_signal(Signal::RefsChanged).await;
    w.drain().await;
    w.git(&w.repo, &["branch", "-f", "feature/new", "HEAD"]);
    w.await_signal(Signal::RefsChanged).await;
}

#[tokio::test]
async fn closing_the_receiver_ends_the_watch() {
    let w = plain();
    drop(w.signals);
    timeout(Duration::from_secs(5), w.follow)
        .await
        .expect("ended");
}

#[tokio::test]
async fn a_symlinked_repository_still_classifies() {
    let mut w = watched(|sandbox| {
        std::os::unix::fs::symlink(sandbox.path(""), sandbox.path("link")).expect("symlink");
        sandbox.path("link").join("repo")
    });
    w.git(
        &w.repo,
        &["commit", "-q", "--allow-empty", "-m", "through a link"],
    );
    w.await_signal(Signal::RefsChanged).await;
}
