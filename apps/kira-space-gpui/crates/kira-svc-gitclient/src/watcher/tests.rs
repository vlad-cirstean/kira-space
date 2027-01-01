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
    let folders = folders("/repo/.git");
    assert_eq!(folders.marks(Path::new(""), true), (true, true));
}
