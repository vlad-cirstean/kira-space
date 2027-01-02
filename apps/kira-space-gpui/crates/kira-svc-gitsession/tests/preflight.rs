use kira_git_porcelain::status::{BranchInfo, EntryKind, StatusEntry, StatusResult};
use kira_svc_gitsession::preflight::*;
use kira_wire::gitpreflight::{
    CheckoutPreflight, CheckoutTarget, CreatesTracking, InProgressKind, InProgressOperation,
    PullBlocker, PullRoute, PullStrategy, PullStrategySource,
};

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn target(kind: &str, name: &str) -> CheckoutTarget {
    CheckoutTarget {
        kind: kind.into(),
        name: name.into(),
    }
}

fn dirty(path: &str, tracked: bool) -> DirtyPath {
    DirtyPath {
        path: path.into(),
        tracked,
    }
}

fn checkout() -> CheckoutInput {
    CheckoutInput {
        target: target("branch", "topic"),
        mode: "switch".into(),
        dirty: Vec::new(),
        rewritten: Vec::new(),
        in_progress: None,
        checked_out_in: None,
        stash_available: false,
    }
}

fn kinds(preflight: &CheckoutPreflight) -> Vec<&str> {
    preflight.blockers.iter().map(|b| b.kind.as_str()).collect()
}

fn operation(files: StateFiles) -> InProgressOperation {
    classify_in_progress(&files, Vec::new()).unwrap_or_else(|| panic!("no operation: {files:?}"))
}

#[test]
fn checkout_blockers_and_routes() {
    // (dirty, rewritten, stash, verdict, blockers, carried, routes)
    type Case = (
        &'static [(&'static str, bool)],
        &'static [&'static str],
        bool,
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
        &'static [&'static str],
    );
    let cases: &[Case] = &[
        (&[], &[], false, "clean", &[], &[], &[]),
        (
            &[("a", true)],
            &["b"],
            false,
            "cleanCarry",
            &[],
            &["a"],
            &[],
        ),
        (&[("a", true)], &[], false, "cleanCarry", &[], &["a"], &[]),
        (
            &[("a", true)],
            &["a"],
            false,
            "blocked",
            &["blockedByTracked"],
            &[],
            &["discard"],
        ),
        (
            &[("a", true)],
            &["a"],
            true,
            "blocked",
            &["blockedByTracked"],
            &[],
            &["discard", "stashAndCarry", "autoStash"],
        ),
        (
            &[("u", false)],
            &["u"],
            false,
            "blocked",
            &["blockedByUntracked"],
            &[],
            &[],
        ),
        (
            &[("u", false)],
            &["u"],
            true,
            "blocked",
            &["blockedByUntracked"],
            &[],
            &["autoStash"],
        ),
        (
            &[("a", true), ("u", false)],
            &["a", "u"],
            false,
            "blocked",
            &["blockedByUntracked", "blockedByTracked"],
            &[],
            &[],
        ),
        (
            &[("a", true), ("u", false)],
            &["a", "u"],
            true,
            "blocked",
            &["blockedByUntracked", "blockedByTracked"],
            &[],
            &["autoStash"],
        ),
    ];
    for (paths, rewritten, stash, verdict, blockers, carried, routes) in cases {
        let got = classify_checkout(CheckoutInput {
            dirty: paths.iter().map(|(p, t)| dirty(p, *t)).collect(),
            rewritten: rewritten.iter().map(|&p| p.to_owned()).collect(),
            stash_available: *stash,
            ..checkout()
        });
        let case = (paths, rewritten, stash);
        assert_eq!(got.verdict, *verdict, "{case:?}");
        assert_eq!(kinds(&got), *blockers, "{case:?}");
        assert_eq!(got.carried, *carried, "{case:?}");
        assert_eq!(got.routes, *routes, "{case:?}");
        assert!(!got.detaches && got.creates_tracking.is_none(), "{case:?}");
    }
}

#[test]
fn checkout_operation_and_worktree_conflicts() {
    let merge = operation(StateFiles {
        merge_head: some("m"),
        ..StateFiles::default()
    });
    let alone = classify_checkout(CheckoutInput {
        in_progress: Some(merge.clone()),
        ..checkout()
    });
    assert_eq!(kinds(&alone), ["inProgressOperation"]);
    assert_eq!(alone.blockers[0].operation.as_ref(), Some(&merge));

    let all = classify_checkout(CheckoutInput {
        in_progress: Some(merge),
        checked_out_in: some("/other"),
        dirty: vec![dirty("u", false), dirty("t", true)],
        rewritten: vec!["u".into(), "t".into()],
        stash_available: true,
        ..checkout()
    });
    assert_eq!(
        kinds(&all),
        [
            "inProgressOperation",
            "worktreeConflict",
            "blockedByUntracked",
            "blockedByTracked"
        ]
    );
    assert_eq!(all.blockers[1].branch, "topic");
    assert_eq!(all.blockers[1].worktree_path, "/other");
    // No stash while an operation is in progress.
    assert!(all.routes.is_empty(), "{:?}", all.routes);

    let conflict = |mode: &str, kind: &str, stash: bool| {
        classify_checkout(CheckoutInput {
            target: target(kind, "topic"),
            mode: mode.into(),
            checked_out_in: some("/other"),
            dirty: vec![dirty("t", true)],
            rewritten: vec!["t".into()],
            stash_available: stash,
            ..checkout()
        })
    };
    assert_eq!(
        conflict("switch", "branch", false).routes,
        ["discard", "detachHere"]
    );
    assert_eq!(
        conflict("switch", "branch", true).routes,
        ["discard", "stashAndCarry", "autoStash", "detachHere"]
    );
    assert_eq!(conflict("detach", "branch", false).routes, ["discard"]);
    assert_eq!(conflict("switch", "sha", false).routes, ["discard"]);
}

#[test]
fn checkout_detaching_and_tracking() {
    let of = |kind: &str, name: &str, mode: &str| {
        classify_checkout(CheckoutInput {
            target: target(kind, name),
            mode: mode.into(),
            ..checkout()
        })
    };
    assert!(of("sha", "abc1234", "switch").detaches);
    assert!(of("tag", "v1.0", "switch").detaches);
    let tracking = of("remoteBranch", "origin/topic", "switch");
    assert!(!tracking.detaches);
    assert_eq!(
        tracking.creates_tracking,
        Some(CreatesTracking {
            branch: "topic".into(),
            upstream: "origin/topic".into()
        })
    );
    let detached = of("remoteBranch", "origin/topic", "detach");
    assert!(detached.detaches && detached.creates_tracking.is_none());
}

#[test]
fn a_staged_rename_dirties_its_source() {
    let status = StatusResult {
        branch: BranchInfo::default(),
        entries: vec![StatusEntry {
            kind: EntryKind::Renamed,
            staged: b'R',
            unstaged: b'.',
            path: "b".into(),
            original_path: "a".into(),
            copy: false,
            similarity: 100,
        }],
    };
    let paths = dirty_paths(&status);
    assert_eq!(paths, [dirty("b", true), dirty("a", true)]);
    let got = classify_checkout(CheckoutInput {
        dirty: paths,
        rewritten: vec!["a".into()],
        ..checkout()
    });
    assert_eq!(got.verdict, "blocked");
}

#[test]
fn in_progress_kinds_and_controls() {
    let head = |merge: bool, pick: bool, revert: bool| StateFiles {
        merge_head: merge.then(|| "abc".to_owned()),
        cherry_pick_head: pick.then(|| "abc".to_owned()),
        revert_head: revert.then(|| "abc".to_owned()),
        ..StateFiles::default()
    };
    let todo = |kind| StateFiles {
        sequencer_dir: true,
        sequencer_todo: Some(kind),
        ..StateFiles::default()
    };
    let apply = |applying| StateFiles {
        rebase_apply_dir: true,
        rebase_apply_applying: applying,
        rebase_head_name: some("refs/heads/side"),
        rebase_onto: some("onto"),
        ..StateFiles::default()
    };
    let rebase = StateFiles {
        rebase_merge_dir: true,
        cherry_pick_head: some("shadowed"),
        sequencer_dir: true,
        ..StateFiles::default()
    };
    let bisect = StateFiles {
        bisect_log: true,
        ..StateFiles::default()
    };
    // (files, kind, [continue, abort, skip, sequence])
    let cases = [
        (
            head(true, false, false),
            InProgressKind::MERGE,
            [true, true, false, false],
        ),
        (
            head(false, true, false),
            InProgressKind::CHERRY_PICK,
            [true, true, true, false],
        ),
        (
            head(false, false, true),
            InProgressKind::REVERT,
            [true, true, true, false],
        ),
        (
            todo(InProgressKind::REVERT),
            InProgressKind::REVERT,
            [true, true, true, true],
        ),
        (
            todo(InProgressKind::CHERRY_PICK),
            InProgressKind::CHERRY_PICK,
            [true, true, true, true],
        ),
        (rebase, InProgressKind::REBASE, [true, true, true, true]),
        (
            apply(false),
            InProgressKind::REBASE,
            [true, true, true, false],
        ),
        (
            apply(true),
            InProgressKind::REBASE,
            [false, false, false, false],
        ),
        (bisect, InProgressKind::BISECT, [false, true, false, false]),
    ];
    for (files, kind, flags) in cases {
        let got = operation(files.clone());
        assert_eq!(got.kind, kind, "{files:?}");
        assert_eq!(
            [
                got.can_continue,
                got.can_abort,
                got.can_skip,
                got.is_sequence
            ],
            flags,
            "{files:?}"
        );
    }
    let am = operation(apply(true));
    assert_eq!(am.head_name, some("refs/heads/side"));
    assert_eq!(am.other_sha, some("onto"));

    assert_eq!(
        classify_in_progress(&StateFiles::default(), Vec::new()),
        None
    );
    let sequencer = StateFiles {
        sequencer_dir: true,
        ..StateFiles::default()
    };
    assert_eq!(classify_in_progress(&sequencer, Vec::new()), None);
    let only = classify_in_progress(&StateFiles::default(), vec!["a".into(), "b".into()])
        .expect("an operation");
    assert_eq!(only.kind, InProgressKind::UNMERGED_ONLY);
    assert_eq!(only.unmerged_count, 2);
    assert!(!only.can_continue && !only.can_abort);
    let conflicted =
        classify_in_progress(&head(true, false, false), vec!["x".into()]).expect("an operation");
    assert!(conflicted.can_continue);
    assert_eq!(conflicted.unmerged_count, 1);
}

#[test]
fn in_progress_descriptions() {
    let rebase = operation(StateFiles {
        rebase_merge_dir: true,
        rebase_head_name: some("refs/heads/side"),
        ..StateFiles::default()
    });
    assert_eq!(describe_in_progress(&rebase), "Rebasing side");
    let revert = operation(StateFiles {
        revert_head: some("d657c6ef00000000"),
        ..StateFiles::default()
    });
    assert_eq!(describe_in_progress(&revert), "Reverting `d657c6e`");
    let only = classify_in_progress(&StateFiles::default(), vec!["a".into()]).expect("one");
    assert_eq!(describe_in_progress(&only), "Unresolved conflict");
}

#[test]
fn pull_strategy_ladder() {
    use PullStrategy as S;
    use PullStrategySource as From;
    let config = |branch: Option<&str>, pull: Option<&str>, ff: Option<&str>| PullConfig {
        branch_rebase: branch.map(str::to_owned),
        pull_rebase: pull.map(str::to_owned),
        pull_ff: ff.map(str::to_owned),
    };
    let none = config(None, None, None);
    let cases = [
        (
            Some(S::MERGE),
            "rebase",
            config(Some("true"), None, None),
            S::MERGE,
            From::EXPLICIT,
        ),
        (
            None,
            "rebase",
            config(Some("false"), None, None),
            S::REBASE,
            From::SETTING,
        ),
        (
            None,
            "auto",
            config(Some("true"), None, None),
            S::REBASE,
            From::BRANCH_CONFIG,
        ),
        (
            None,
            "",
            config(Some("interactive"), Some("false"), None),
            S::REBASE,
            From::BRANCH_CONFIG,
        ),
        (
            None,
            "",
            config(Some("false"), None, None),
            S::MERGE,
            From::BRANCH_CONFIG,
        ),
        (
            None,
            "",
            config(Some("merges"), None, None),
            S::REBASE,
            From::BRANCH_CONFIG,
        ),
        (
            None,
            "",
            config(None, Some("merges"), Some("only")),
            S::REBASE,
            From::PULL_CONFIG,
        ),
        (
            None,
            "",
            config(None, None, Some("only")),
            S::FF_ONLY,
            From::PULL_CONFIG,
        ),
        (None, "", none.clone(), S::FF_ONLY, From::DEFAULT),
        (
            None,
            "",
            config(Some("bogus"), None, None),
            S::FF_ONLY,
            From::DEFAULT,
        ),
    ];
    for (explicit, setting, config, strategy, source) in cases {
        let got = resolve_pull_strategy(explicit, setting, &config);
        assert_eq!(got, (strategy, source), "{setting} {config:?}");
    }

    for raw in ["yes", "On", "1", "True", "i", "m"] {
        assert_eq!(map_rebase_value(Some(raw)), Some(S::REBASE), "{raw}");
    }
    for raw in ["no", "Off", "0", "False"] {
        assert_eq!(map_rebase_value(Some(raw)), Some(S::MERGE), "{raw}");
    }

    let merges = |strategy: S, source: From, branch: Option<&str>, pull: Option<&str>| {
        resolve_rebase_merges(&strategy, &source, &config(branch, pull, None))
    };
    for raw in ["merges", "Merges", "m", "M"] {
        assert!(
            merges(S::REBASE, From::PULL_CONFIG, None, Some(raw)),
            "{raw}"
        );
        assert!(
            merges(S::REBASE, From::BRANCH_CONFIG, Some(raw), None),
            "{raw}"
        );
    }
    for raw in ["true", "interactive", "false", ""] {
        assert!(
            !merges(S::REBASE, From::PULL_CONFIG, None, Some(raw)),
            "{raw}"
        );
    }
    // Only the key that decided counts.
    let both = Some("merges");
    assert!(!merges(S::REBASE, From::BRANCH_CONFIG, Some("true"), both));
    assert!(!merges(S::REBASE, From::SETTING, both, both));
    assert!(!merges(S::REBASE, From::EXPLICIT, both, both));
    assert!(!merges(S::REBASE, From::DEFAULT, None, None));
    assert!(!merges(S::MERGE, From::PULL_CONFIG, None, Some("false")));
}

#[test]
fn pull_blocks_a_dirty_rewrite() {
    let of = |strategy, dirty| {
        classify_pull(PullInput {
            strategy,
            source: PullStrategySource::DEFAULT,
            rebase_merges: false,
            upstream: None,
            ahead: 2,
            behind: 3,
            dirty,
        })
    };
    let blocked = of(PullStrategy::MERGE, true);
    assert_eq!(blocked.blockers, [PullBlocker::DIRTY_NON_FAST_FORWARD]);
    assert_eq!(blocked.routes, [PullRoute::STASH_AND_CARRY]);
    assert!(of(PullStrategy::FF_ONLY, true).blockers.is_empty());
    assert!(of(PullStrategy::REBASE, false).blockers.is_empty());
}

#[test]
fn protected_branches_and_push() {
    let patterns = |list: &[&str]| list.iter().map(|&p| p.to_owned()).collect::<Vec<_>>();
    let cases: &[(&str, &[&str], Option<&str>)] = &[
        ("main", &["main", "master", "release/*"], Some("main")),
        ("release/1.2", &["main", "release/*"], Some("release/*")),
        ("release/1.2/hotfix", &["release/*"], None),
        ("releases/1.2", &["release/*"], None),
        ("topic", &[], None),
        ("release/**", &["release/**"], Some("release/**")),
        ("release/1.2/hotfix", &["release/**"], None),
        ("weird*name", &["weird*name"], Some("weird*name")),
        ("weird*name", &["main"], None),
    ];
    for (branch, list, want) in cases {
        let list = patterns(list);
        assert_eq!(match_protected_branch(branch, &list), *want, "{branch}");
    }

    let protected = patterns(&["main"]);
    let got = classify_push(PushInput {
        branch: "main".into(),
        upstream: some("refs/remotes/origin/main"),
        ahead: 2,
        behind: 0,
        remote_tip: some("abc123"),
        protected: &protected,
    });
    assert!(!got.would_set_upstream && got.fast_forward);
    assert_eq!(got.protected_by, some("main"));
    let new = classify_push(PushInput {
        branch: "topic".into(),
        upstream: None,
        ahead: 0,
        behind: 0,
        remote_tip: None,
        protected: &protected,
    });
    assert!(new.would_set_upstream && new.protected_by.is_none());
}

#[test]
fn stash_branch_name_and_checkout() {
    let clean = classify_checkout(checkout());
    let blocked = classify_checkout(CheckoutInput {
        dirty: vec![dirty("a", true)],
        rewritten: vec!["a".into()],
        ..checkout()
    });
    let exists = "A branch with this name already exists.";
    // (name, exists, checkout, verdict, valid, error)
    let cases = [
        ("new", false, &clean, "clean", true, None),
        ("new", false, &blocked, "blocked", true, None),
        ("topic", true, &clean, "invalidName", true, Some(exists)),
        (
            "bad@{0}",
            false,
            &clean,
            "invalidName",
            false,
            Some("Name cannot contain '@{' (reserved by git's reflog shorthand)."),
        ),
        (
            "",
            false,
            &clean,
            "invalidName",
            false,
            Some("Name cannot be empty."),
        ),
        (
            "-x",
            false,
            &clean,
            "invalidName",
            false,
            Some("Name cannot start with '-'."),
        ),
    ];
    for (name, taken, checkout, verdict, valid, error) in cases {
        let got = classify_stash_branch(StashBranchInput {
            name: name.into(),
            exists: taken,
            checkout: checkout.clone(),
        });
        assert_eq!(got.verdict, verdict, "{name}");
        assert_eq!(got.name.valid, valid, "{name}");
        assert_eq!(got.name.error.as_deref(), error, "{name}");
        assert_eq!(got.name.exists, taken, "{name}");
        assert_eq!(&got.checkout, checkout, "{name}");
    }
}

fn add() -> WorktreeAddInput {
    WorktreeAddInput {
        path: "/repos/wt".into(),
        mode: "newBranch".into(),
        branch: "topic".into(),
        start_point: "main".into(),
        path_exists: false,
        path_inside_repo: false,
        path_inside_git_dir: false,
        parent_missing: false,
        checked_out_elsewhere: None,
        branch_exists: false,
        start_point_resolves: true,
    }
}

#[test]
fn worktree_add_blockers_notes_and_routes() {
    let blockers = |input| {
        let got = classify_worktree_add(input);
        assert_eq!(got.verdict == "clean", got.blockers.is_empty());
        let kinds: Vec<String> = got.blockers.into_iter().map(|b| b.kind).collect();
        (kinds, got.routes)
    };
    assert_eq!(blockers(add()), (vec![], vec![]));
    let empty = WorktreeAddInput {
        path: String::new(),
        ..add()
    };
    assert_eq!(blockers(empty).0, ["invalidPath"]);
    let inside = WorktreeAddInput {
        path_inside_git_dir: true,
        ..add()
    };
    assert_eq!(blockers(inside).0, ["invalidPath"]);

    let elsewhere = |path_exists| WorktreeAddInput {
        mode: "existingBranch".into(),
        checked_out_elsewhere: some("/other"),
        path_exists,
        ..add()
    };
    assert_eq!(
        blockers(elsewhere(false)),
        (
            vec!["branchCheckedOutElsewhere".into()],
            vec!["detachHere".into()]
        )
    );
    assert_eq!(
        blockers(elsewhere(true)),
        (
            vec!["pathExists".into(), "branchCheckedOutElsewhere".into()],
            vec![]
        )
    );
    let got = classify_worktree_add(elsewhere(false));
    assert_eq!(got.blockers[0].branch, "topic");
    assert_eq!(got.blockers[0].worktree_path, "/other");

    let all = WorktreeAddInput {
        path: String::new(),
        path_exists: true,
        branch_exists: true,
        start_point_resolves: false,
        checked_out_elsewhere: some("/other"),
        start_point: "no-such-ref".into(),
        ..add()
    };
    assert_eq!(
        blockers(all).0,
        [
            "invalidPath",
            "pathExists",
            "branchExists",
            "unknownStartPoint"
        ]
    );
    let unknown = classify_worktree_add(WorktreeAddInput {
        start_point: "no-such-ref".into(),
        start_point_resolves: false,
        ..add()
    });
    assert_eq!(unknown.blockers[0].start_point, "no-such-ref");

    let notes = classify_worktree_add(WorktreeAddInput {
        mode: "detach".into(),
        path_inside_repo: true,
        parent_missing: true,
        ..add()
    });
    assert_eq!(notes.verdict, "clean");
    let notes: Vec<&str> = notes.notes.iter().map(|n| n.kind.as_str()).collect();
    assert_eq!(
        notes,
        ["pathInsideRepo", "parentDirectoryMissing", "detachedHead"]
    );
}

#[test]
fn worktree_remove_blockers_and_confirmation() {
    let of = |input| {
        let got = classify_worktree_remove(input);
        let kinds: Vec<String> = got.blockers.iter().map(|b| b.kind.clone()).collect();
        (got, kinds)
    };
    let listed = || WorktreeRemoveInput {
        path: "/repos/wt".into(),
        is_worktree: true,
        ..WorktreeRemoveInput::default()
    };
    let (clean, kinds) = of(listed());
    assert!(clean.verdict == "clean" && kinds.is_empty() && clean.routes.is_empty());

    let (dirty, _) = of(WorktreeRemoveInput {
        dirty_token: "tok".into(),
        ..listed()
    });
    assert_eq!(dirty.verdict, "dirty");
    assert!(dirty.requires_typed_confirmation);
    assert_eq!(dirty.confirm_token, "tok");
    assert_eq!(dirty.routes, ["force"]);

    let (locked, kinds) = of(WorktreeRemoveInput {
        locked_reason: some("why"),
        dirty_token: "tok".into(),
        ..listed()
    });
    assert_eq!(kinds, ["locked"]);
    assert_eq!(locked.blockers[0].reason, "why");
    assert!(locked.routes.is_empty() && locked.confirm_token.is_empty());

    let (open, kinds) = of(WorktreeRemoveInput {
        open_elsewhere: true,
        dirty_token: "tok".into(),
        ..listed()
    });
    assert_eq!(kinds, ["openInAnotherWindow"]);
    assert_eq!(open.verdict, "blocked");

    let (_, kinds) = of(WorktreeRemoveInput {
        path: "/etc/passwd".into(),
        is_worktree: false,
        is_main: true,
        is_current: true,
        open_elsewhere: true,
        locked_reason: some("x"),
        dirty_token: "tok".into(),
    });
    assert_eq!(
        kinds,
        [
            "notAWorktree",
            "mainWorktree",
            "currentWorktree",
            "openInAnotherWindow",
            "locked"
        ]
    );
}
