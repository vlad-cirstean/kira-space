//! The builders whose rule only a real git shows.

use std::path::Path;
use std::process::Command;

use kira_git_porcelain::Args;
use kira_git_porcelain::containment::{log_patch_args, three_dot_diff_args};
use kira_git_porcelain::log::{WalkSpec, log_session_args};
use kira_git_porcelain::refs::heads_refs_args;
use kira_git_porcelain::show::{parse_show_body_and_signature, show_body_and_signature_args};
use kira_git_porcelain::working_diff::{empty_tree_hash_args, parse_empty_tree_hash};
use tempfile::TempDir;

/// Git with no configuration of the user's, and a fixed identity.
fn command(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .env("HOME", dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for who in ["AUTHOR", "COMMITTER"] {
        command
            .env(format!("GIT_{who}_NAME"), "Kira Fixture")
            .env(format!("GIT_{who}_EMAIL"), "fixture@kira.test");
    }
    command
}

fn git<I, S>(dir: &Path, args: I) -> Vec<u8>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let out = command(dir).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn repo() -> TempDir {
    let dir = TempDir::new().unwrap();
    git(dir.path(), ["init", "-q", "-b", "main"]);
    dir
}

fn commit(dir: &Path, content: &str, message: &str) {
    std::fs::write(dir.join("a.txt"), content).unwrap();
    git(dir, ["add", "a.txt"]);
    git(dir, ["commit", "-q", "--cleanup=verbatim", "-m", message]);
}

fn with_remote_head() -> (TempDir, TempDir) {
    let (dir, remote) = (repo(), TempDir::new().unwrap());
    commit(dir.path(), "hello\n", "c1");
    git(remote.path(), ["init", "-q", "--bare", "-b", "main"]);
    git(
        dir.path(),
        [
            "remote".as_ref(),
            "add".as_ref(),
            "origin".as_ref(),
            remote.path().as_os_str(),
        ],
    );
    git(dir.path(), ["push", "-q", "-u", "origin", "main"]);
    git(dir.path(), ["remote", "set-head", "origin", "main"]);
    (dir, remote)
}

fn output(dir: &Path, args: Args) -> String {
    String::from_utf8_lossy(&git(dir, args)).into_owned()
}

#[test]
fn heads_refs_args_exclude_the_remote_head_pointer() {
    let (dir, _remote) = with_remote_head();
    let out = output(dir.path(), heads_refs_args());
    assert!(!out.contains("refs/remotes/origin/HEAD"), "{out}");
    assert!(out.contains("refs/remotes/origin/main"), "{out}");
}

#[test]
fn log_session_args_exclude_the_remote_head_decoration() {
    let (dir, _remote) = with_remote_head();
    let out = output(dir.path(), log_session_args(&WalkSpec::default()));
    assert!(!out.contains("refs/remotes/origin/HEAD"), "{out}");
    assert!(out.contains("refs/remotes/origin/main"), "{out}");
}

/// Coloured patch text holds no patch for `patch-id`.
#[test]
fn patch_builders_ignore_user_color_diff_always() {
    let dir = repo();
    commit(dir.path(), "one\n", "first");
    commit(dir.path(), "one\ntwo\n", "second");
    git(dir.path(), ["config", "color.diff", "always"]);
    for args in [
        log_patch_args("HEAD", 2),
        three_dot_diff_args("HEAD~1", "HEAD"),
    ] {
        let out = output(dir.path(), args);
        assert!(!out.contains('\u{1b}'), "{out:?}");
        assert!(out.contains("diff --git"), "{out:?}");
    }
}

#[test]
fn parse_show_body_and_signature_trailer_with_0x1f() {
    let dir = repo();
    commit(
        dir.path(),
        "a\n",
        "Subject\n\nbody text\n\nReviewed-by: x\u{1f}y\n",
    );
    let raw = git(dir.path(), show_body_and_signature_args("HEAD"));
    let (_, trailers, body) = parse_show_body_and_signature(&raw).unwrap();
    assert_eq!(trailers.len(), 1);
    assert_eq!(body, "body text");
}

#[test]
fn empty_tree_hash_args_match_the_repository_object_format() {
    let sha1 = repo();
    assert_eq!(
        parse_empty_tree_hash(&git(sha1.path(), empty_tree_hash_args())),
        "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
    );
    let sha256 = TempDir::new().unwrap();
    let made = command(sha256.path())
        .args(["init", "-q", "--object-format=sha256", "-b", "main"])
        .output()
        .unwrap();
    if !made.status.success() {
        return;
    }
    assert_eq!(
        parse_empty_tree_hash(&git(sha256.path(), empty_tree_hash_args())),
        "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321"
    );
}
