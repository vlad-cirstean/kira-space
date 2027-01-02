//! Write argument lists, push output, progress lines and error classes.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::time::Duration;

use kira_base::clock::ManualClock;
use kira_git_porcelain::op_error::{classify_op_error, classify_remote_error, remote_message};
use kira_git_porcelain::ops::{pull_config_args, stash_push_args};
use kira_git_porcelain::progress::{MAX_BUFFERED_LINE, Progress, ProgressParser, Throttle};
use kira_git_porcelain::push::{parse_push_porcelain, push_updates};

#[test]
fn stash_paths_are_literal_and_keep_their_bytes() {
    let path = OsString::from_vec(b"d/\xff*.txt".to_vec());
    let args = stash_push_args(Some("m"), true, false, &[path]);
    assert_eq!(
        args.last().map(|a| a.as_bytes()),
        Some(&b":(literal)d/\xff*.txt"[..])
    );
}

#[test]
fn pull_config_quotes_the_branch() {
    let args = pull_config_args("a(b.c");
    assert_eq!(
        args.last().and_then(|a| a.to_str()),
        Some(r"^(pull\.(rebase|ff)|branch\.a\(b\.c\.rebase)$")
    );
}

#[test]
fn op_errors_by_kind() {
    let cases: &[(&str, &str)] = &[
        (
            "fatal: A branch named 'feature2' already exists.",
            "AlreadyExists",
        ),
        ("fatal: tag 'v1.0' already exists", "AlreadyExists"),
        (
            "error: The branch 'feature2' is not fully merged.\nIf you are sure you want to delete it, run 'git branch -D feature2'.",
            "NotFullyMerged",
        ),
        (
            "fatal: 'feature2' is already used by worktree at '/tmp/g5b-wt'",
            "WorktreeConflict",
        ),
        (
            "error: cannot delete branch 'feature2' used by worktree at '/tmp/g5b-wt'",
            "WorktreeConflict",
        ),
        (
            "error: The following untracked working tree files would be overwritten by checkout:\n\tonlyonside.txt",
            "UntrackedWouldBeOverwritten",
        ),
        (
            "error: Untracked working tree file 'onlyonside.txt' would be overwritten by merge.",
            "UntrackedWouldBeOverwritten",
        ),
        (
            "error: conflicts in index. Try without --index.",
            "StashIndexConflict",
        ),
        (
            "error: Your local changes to the following files would be overwritten by checkout:\n\tf.txt",
            "DirtyWorktree",
        ),
        (
            "fatal: '../wt-m4' contains modified or untracked files, use --force to delete it",
            "DirtyWorktree",
        ),
        (
            "error: cannot rebase: You have unstaged changes.",
            "DirtyWorktree",
        ),
        (
            "error: cannot rebase: Your index contains uncommitted changes.",
            "DirtyWorktree",
        ),
        (
            "fatal: cannot remove a locked working tree, lock reason: testing lock reason\nuse 'remove -f -f' to override or unlock first",
            "WorktreeLocked",
        ),
        (
            "fatal: cannot switch branch while reverting",
            "OperationInProgress",
        ),
        (
            "fatal: There is no merge in progress (MERGE_HEAD missing).",
            "OperationInProgress",
        ),
        ("error: could not revert 7c7eba7... c1", "Conflict"),
        ("fatal: reference is not a tree: bogus", "NotFound"),
        ("fatal: invalid reference: notabranch", "NotFound"),
        ("fatal: bad object abc123", "NotFound"),
        ("fatal: no such branch/commit 'nosuchbranchxyz'", "NotFound"),
        (
            "CONFLICT (content): Merge conflict in f.txt\nerror: could not apply c8fd25a... c3 on feat2",
            "Conflict",
        ),
        (
            "fatal: Unable to create '/repo/.git/index.lock': File exists.",
            "LockHeld",
        ),
        (
            "fatal: Unable to create '/repo/.git/refs/heads/foo.lock': Another git process seems to be running in this repository.",
            "LockHeld",
        ),
        ("fatal: something entirely unrecognised happened", "Unknown"),
        (
            " ! [rejected]        main -> main (pre-receive hook declined)",
            "HookRejected",
        ),
        (
            " ! [rejected]        main -> main (stale info)",
            "LeaseViolation",
        ),
        (
            " ! [rejected]        main -> main (remote ref updated since checkout)",
            "RemoteRefUpdated",
        ),
        (
            " ! [rejected]        main -> main (fetch first)",
            "NonFastForward",
        ),
        (
            "fatal: Not possible to fast-forward, aborting.",
            "NonFastForward",
        ),
        (
            "fatal: could not read Username for 'https://example.com': terminal prompts disabled",
            "AuthFailed",
        ),
        (
            "error: unable to read askpass response from '/tmp/kira-askpass-x/shim'",
            "AuthFailed",
        ),
        (
            "fatal: Authentication failed for 'https://example.com/repo.git/'",
            "AuthFailed",
        ),
        (
            "fatal: unable to access 'https://example.com/repo.git/': Could not resolve host: example.com",
            "NetworkFailed",
        ),
        (
            "ssh: connect to host example.com port 22: Connection refused",
            "NetworkFailed",
        ),
        // A commit subject and a path must not decide.
        (
            "error: could not apply c8fd25a... Handle connection refused",
            "Conflict",
        ),
        (
            r#"error: could not revert c8fd25a... Revert "already exists in the changelog""#,
            "Conflict",
        ),
        (
            "Auto-merging the file already exists.md\nCONFLICT (content): Merge conflict in the file already exists.md",
            "Conflict",
        ),
        (
            "remote: Repository not found.\nfatal: repository 'https://github.com/x/y.git/' not found",
            "RemoteNotFound",
        ),
        (
            "error: unable to delete 'fx': remote ref does not exist",
            "RemoteRefMissing",
        ),
        (
            "error: Your local changes to the following files would be overwritten by checkout:\n\tdocs/errors/already exists.md\nAborting\n",
            "DirtyWorktree",
        ),
    ];
    for (stderr, want) in cases {
        assert_eq!(classify_op_error(stderr), *want, "{stderr:?}");
    }
}

#[test]
fn the_porcelain_reason_stands_before_stderr() {
    assert_eq!(
        classify_remote_error(
            "pre-receive hook declined",
            "error: failed to push some refs"
        ),
        "HookRejected"
    );
    assert_eq!(
        classify_remote_error(
            "",
            "error: unable to delete 'fx': remote ref does not exist"
        ),
        "RemoteRefMissing"
    );
    assert_eq!(
        remote_message("remote: one   \nfatal: x\nremote: two\n"),
        "one\ntwo"
    );
}

fn push(writes: &[&[u8]]) -> Vec<Progress> {
    let mut parser = ProgressParser::default();
    let mut got = Vec::new();
    for write in writes {
        parser.push(write, |p| got.push(p));
    }
    got
}

fn counted(phase: &str, percent: i64, done: i64, total: i64, remote: bool) -> Progress {
    Progress {
        phase: phase.into(),
        percent: Some(percent),
        done: Some(done),
        total: Some(total),
        remote,
    }
}

fn finished(phase: &str, done: i64, remote: bool) -> Progress {
    Progress {
        phase: phase.into(),
        done: Some(done),
        remote,
        ..Progress::default()
    }
}

#[test]
fn progress_of_a_push_and_a_fetch() {
    assert_eq!(
        push(&[b"Enumerating objects: 1, done.\nCounting objects: 100% (1/1)\rCounting objects: 100% (1/1), done.\n"]),
        [
            finished("Enumerating objects", 1, false),
            counted("Counting objects", 100, 1, 1, false),
            counted("Counting objects", 100, 1, 1, false),
        ]
    );
    assert_eq!(
        push(&[b"remote: Enumerating objects: 5, done.        \nremote: Counting objects:  20% (1/5)\rremote: Counting objects: 100% (5/5), done.        \nFrom ../rem\n * branch            main       -> FETCH_HEAD\n"]),
        [
            finished("Enumerating objects", 5, true),
            counted("Counting objects", 20, 1, 5, true),
            counted("Counting objects", 100, 5, 5, true),
        ]
    );
}

#[test]
fn progress_split_across_chunks_and_noise() {
    assert_eq!(
        push(&[
            b"Receiving objects:  5",
            b"0% (5/10)\r",
            b"Receiving objects: 100% (10/10), done.\n",
        ]),
        [
            counted("Receiving objects", 50, 5, 10, false),
            counted("Receiving objects", 100, 10, 10, false),
        ]
    );
    assert_eq!(
        push(&[b"hint: some unrelated hint text\nEverything up-to-date\n"]),
        []
    );
}

#[test]
fn an_oversized_line_is_dropped_and_the_next_decodes() {
    let huge = vec![b'x'; MAX_BUFFERED_LINE + 1000];
    assert_eq!(
        push(&[&huge, b"Receiving objects: 50% (5/10)\n"]),
        [counted("Receiving objects", 50, 5, 10, false)]
    );
}

#[test]
fn throttle_drops_percentages_only() {
    let clock = ManualClock::new();
    let mut throttle = Throttle::new(Duration::from_millis(100));
    let percent = |p| counted("x", p, 0, 0, false);
    assert!(throttle.passes(&percent(10), &*clock));
    assert!(!throttle.passes(&percent(20), &*clock));
    clock.advance(Duration::from_millis(50));
    assert!(!throttle.passes(&percent(30), &*clock));
    assert!(throttle.passes(&percent(100), &*clock));
    assert!(throttle.passes(&finished("x", 1, false), &*clock));
    clock.advance(Duration::from_millis(50));
    assert!(throttle.passes(&percent(40), &*clock));
}

#[test]
fn push_output_and_its_updates() {
    let raw = b"To ../rem.git\n \trefs/heads/main:refs/heads/main\tddba93b..1998b87\n+\trefs/heads/f:refs/heads/f\tebe905a...b14ae70 (forced update)\n*\trefs/heads/fq:refs/heads/fq\t[new branch]\n!\trefs/heads/x:refs/heads/x\t[rejected] (stale info)\n=\trefs/heads/y:refs/heads/y\t[up to date]\nbranch 'fq' set up to track 'origin/fq'.\nDone\n";
    let statuses = parse_push_porcelain(raw);
    let reasons: Vec<&str> = statuses.iter().map(|s| s.reason.as_str()).collect();
    assert_eq!(reasons, ["", "forced update", "", "stale info", ""]);
    let updates: Vec<_> = push_updates(&statuses)
        .into_iter()
        .map(|u| (u.r#ref, u.from, u.to, u.forced))
        .collect();
    let s = |t: &str| Some(t.to_owned());
    assert_eq!(
        updates,
        [
            ("refs/heads/main".into(), s("ddba93b"), s("1998b87"), false),
            ("refs/heads/f".into(), s("ebe905a"), s("b14ae70"), true),
            ("refs/heads/fq".into(), None, None, false),
        ]
    );
    assert_eq!(parse_push_porcelain(b""), []);
}
