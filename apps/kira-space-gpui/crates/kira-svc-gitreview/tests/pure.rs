//! Projection of reviewed lines and the choice of a base.

#[cfg(test)]
mod cases {
    /// Name, reviewed range, hunks, current line count, projection.
    type Projection = (&'static str, LineRange, Vec<DiffHunk>, i64, Vec<LineRange>);

    use kira_svc_gitreview::base::{Input, classify};
    use kira_svc_gitreview::project::{deleted_ranges, project_ranges};
    use kira_wire::gitreview::{Candidate, LineRange, Reason};
    use kira_wire::porcelain::{DiffHunk, DiffLine, DiffLineKind, RefRow};

    fn lr(start: i64, end: i64) -> LineRange {
        LineRange { start, end }
    }

    fn line(kind: DiffLineKind, old_line: Option<i64>, new_line: Option<i64>) -> DiffLine {
        DiffLine {
            kind,
            old_line,
            new_line,
            ..DiffLine::default()
        }
    }

    fn context(old: i64, new: i64) -> DiffLine {
        line(DiffLineKind::CONTEXT, Some(old), Some(new))
    }

    fn del(old: i64) -> DiffLine {
        line(DiffLineKind::DEL, Some(old), None)
    }

    fn add(new: i64) -> DiffLine {
        line(DiffLineKind::ADD, None, Some(new))
    }

    fn hunk(old: (i64, i64), new: (i64, i64), lines: Vec<DiffLine>) -> DiffHunk {
        DiffHunk {
            old_start: old.0,
            old_lines: old.1,
            new_start: new.0,
            new_lines: new.1,
            lines,
            ..DiffHunk::default()
        }
    }

    #[test]
    fn ranges_project_through_hunks() {
        let grow = || {
            hunk(
                (8, 5),
                (8, 7),
                vec![
                    context(8, 8),
                    context(9, 9),
                    del(10),
                    add(10),
                    add(11),
                    add(12),
                    context(11, 13),
                    context(12, 14),
                ],
            )
        };
        let cases: Vec<Projection> = vec![
            (
                "no hunks is identity",
                lr(5, 20),
                vec![],
                100,
                vec![lr(5, 20)],
            ),
            (
                "before every hunk",
                lr(1, 4),
                vec![grow()],
                100,
                vec![lr(1, 4)],
            ),
            (
                "after every hunk shifts",
                lr(20, 25),
                vec![grow()],
                100,
                vec![lr(22, 27)],
            ),
            (
                "spanning a hunk",
                lr(9, 12),
                vec![grow()],
                100,
                vec![lr(9, 9), lr(13, 14)],
            ),
            ("only deleted lines", lr(10, 10), vec![grow()], 100, vec![]),
            (
                "a pure insertion",
                lr(4, 6),
                vec![hunk((5, 0), (5, 3), vec![add(5), add(6), add(7)])],
                100,
                vec![lr(4, 4), lr(8, 9)],
            ),
            (
                "a hunk at line 1",
                lr(1, 3),
                vec![hunk((1, 2), (1, 1), vec![del(1), context(2, 1)])],
                100,
                vec![lr(1, 2)],
            ),
            (
                "a hunk at the end",
                lr(18, 20),
                vec![hunk((18, 2), (18, 1), vec![context(18, 18), del(19)])],
                18,
                vec![lr(18, 18)],
            ),
            (
                "two hunks of opposite deltas",
                lr(1, 30),
                vec![
                    hunk((5, 0), (6, 3), vec![add(6), add(7), add(8)]),
                    hunk((10, 2), (13, 0), vec![del(10), del(11)]),
                ],
                100,
                vec![lr(1, 4), lr(8, 31)],
            ),
            ("clamped", lr(90, 110), vec![], 100, vec![lr(90, 100)]),
            ("past the end", lr(150, 200), vec![], 100, vec![]),
        ];
        for (name, from, hunks, count, want) in cases {
            assert_eq!(project_ranges(&[from], &hunks, count), want, "{name}");
        }
    }

    #[test]
    fn nothing_projects_to_nothing() {
        assert!(project_ranges(&[], &[], 100).is_empty());
    }

    #[test]
    fn deleted_lines_of_the_reviewed_ranges() {
        let one = |lines| vec![hunk((0, 0), (0, 0), lines)];
        let cases: Vec<(&str, LineRange, Vec<DiffHunk>, Vec<LineRange>)> = vec![
            ("no hunks", lr(1, 5), vec![], vec![]),
            ("pure insertion", lr(1, 5), one(vec![add(3)]), vec![]),
            (
                "inside",
                lr(2, 6),
                one(vec![del(3), del(4)]),
                vec![lr(3, 4)],
            ),
            (
                "straddling",
                lr(4, 6),
                one(vec![del(3), del(4), del(5)]),
                vec![lr(4, 5)],
            ),
            ("outside", lr(4, 6), one(vec![del(1), del(9)]), vec![]),
            (
                "a replaced line",
                lr(2, 3),
                one(vec![del(2), add(2)]),
                vec![lr(2, 2)],
            ),
            (
                "whole file",
                lr(1, 3),
                one(vec![del(1), del(2), del(3)]),
                vec![lr(1, 3)],
            ),
            (
                "two hunks",
                lr(1, 10),
                [one(vec![del(2)]), one(vec![del(7), del(8)])].concat(),
                vec![lr(2, 2), lr(7, 8)],
            ),
        ];
        for (name, from, hunks, want) in cases {
            assert_eq!(deleted_ranges(&[from], &hunks), want, "{name}");
        }
    }

    fn row(name: &str, kind: &str, upstream: Option<&str>, is_head: bool) -> RefRow {
        RefRow {
            short_name: name.to_owned(),
            kind: kind.to_owned(),
            upstream: upstream.map(str::to_owned),
            is_head,
            ..RefRow::default()
        }
    }

    fn local(name: &str) -> RefRow {
        row(name, "branch", None, false)
    }

    fn remote(name: &str) -> RefRow {
        row(name, "remoteBranch", None, false)
    }

    struct Case {
        name: &'static str,
        upstream: Option<&'static str>,
        branches: Vec<RefRow>,
        remotes: Vec<RefRow>,
        origin_head: &'static str,
        configured: &'static [&'static str],
        base: Option<&'static str>,
        reason: Reason,
        candidates: Vec<(&'static str, &'static str, Reason)>,
    }

    impl Default for Case {
        fn default() -> Self {
            Self {
                name: "",
                upstream: None,
                branches: vec![local("feature-x")],
                remotes: vec![],
                origin_head: "",
                configured: &[],
                base: None,
                reason: Reason::NONE,
                candidates: vec![],
            }
        }
    }

    #[test]
    fn the_base_of_a_branch() {
        use Reason as R;
        let head = |name| row(name, "branch", None, true);
        let default = |name| (name, "branch", R::DEFAULT_BRANCH);
        let cases = [
            Case {
                name: "a same-name upstream falls through",
                upstream: Some("refs/remotes/origin/feature-x"),
                branches: vec![local("feature-x"), head("main")],
                remotes: vec![remote("origin/feature-x")],
                origin_head: "origin/main",
                configured: &["main", "master"],
                base: Some("main"),
                reason: R::DEFAULT_BRANCH,
                candidates: vec![
                    ("origin/feature-x", "remoteBranch", R::UPSTREAM),
                    default("main"),
                ],
            },
            Case {
                name: "another upstream is honoured",
                upstream: Some("refs/remotes/origin/develop"),
                remotes: vec![remote("origin/develop")],
                base: Some("origin/develop"),
                reason: R::UPSTREAM,
                candidates: vec![("origin/develop", "remoteBranch", R::UPSTREAM)],
                ..Case::default()
            },
            Case {
                name: "a local upstream is honoured",
                upstream: Some("refs/heads/main"),
                branches: vec![local("feature-x"), local("main")],
                base: Some("main"),
                reason: R::UPSTREAM,
                candidates: vec![("main", "branch", R::UPSTREAM)],
                ..Case::default()
            },
            Case {
                name: "a gone upstream falls through",
                upstream: Some("refs/remotes/origin/gone"),
                configured: &["main"],
                ..Case::default()
            },
            Case {
                name: "origin/HEAD resolves",
                remotes: vec![remote("origin/main")],
                origin_head: "origin/main",
                base: Some("origin/main"),
                reason: R::DEFAULT_BRANCH,
                candidates: vec![("origin/main", "remoteBranch", R::DEFAULT_BRANCH)],
                ..Case::default()
            },
            Case {
                name: "no origin/HEAD takes a configured name",
                branches: vec![local("feature-x"), local("master")],
                configured: &["main", "master"],
                base: Some("master"),
                reason: R::DEFAULT_BRANCH,
                candidates: vec![default("master")],
                ..Case::default()
            },
            Case {
                name: "a dangling origin/HEAD falls through",
                branches: vec![local("feature-x"), local("main")],
                origin_head: "origin/nonexistent",
                configured: &["main"],
                base: Some("main"),
                reason: R::DEFAULT_BRANCH,
                candidates: vec![default("main")],
                ..Case::default()
            },
            Case {
                name: "configured order picks",
                branches: vec![local("feature-x"), local("develop"), local("master")],
                configured: &["main", "develop", "master"],
                base: Some("develop"),
                reason: R::DEFAULT_BRANCH,
                candidates: vec![default("develop"), default("master")],
                ..Case::default()
            },
            Case {
                name: "absent configured names are skipped",
                configured: &["main", "master"],
                ..Case::default()
            },
            Case {
                name: "no branches at all",
                branches: vec![],
                ..Case::default()
            },
            Case {
                name: "order and one entry per ref",
                upstream: Some("refs/remotes/origin/feature-x"),
                branches: vec![local("feature-x"), head("main"), local("develop")],
                remotes: vec![remote("origin/feature-x"), remote("origin/main")],
                origin_head: "origin/main",
                configured: &["main", "develop"],
                base: Some("origin/main"),
                reason: R::DEFAULT_BRANCH,
                candidates: vec![
                    ("origin/feature-x", "remoteBranch", R::UPSTREAM),
                    ("origin/main", "remoteBranch", R::DEFAULT_BRANCH),
                    default("main"),
                    default("develop"),
                ],
            },
        ];
        for case in cases {
            let branch = row("feature-x", "branch", case.upstream, false);
            let configured: Vec<String> = case.configured.iter().map(|&s| s.to_owned()).collect();
            let got = classify(&Input {
                branch: &branch,
                branches: &case.branches,
                remote_branches: &case.remotes,
                origin_head: case.origin_head,
                candidates: &configured,
            });
            assert_eq!(got.base.as_deref(), case.base, "{}", case.name);
            assert_eq!(got.reason, case.reason, "{}", case.name);
            let want: Vec<Candidate> = case
                .candidates
                .into_iter()
                .map(|(name, kind, reason)| Candidate {
                    r#ref: name.to_owned(),
                    kind: kind.to_owned(),
                    reason,
                })
                .collect();
            assert_eq!(got.candidates, want, "{}", case.name);
        }
    }
}
