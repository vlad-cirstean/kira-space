use kira_git_porcelain::log::*;
use kira_git_porcelain::records::FieldGrouper;
use kira_wire::porcelain::{CommitIdentity, DecorationRef, DecorationRefKind};

use crate::records;

fn walk(spec: WalkSpec) -> Vec<String> {
    rev_set_args(&spec)
        .into_iter()
        .map(|a| a.into_string().unwrap())
        .collect()
}

fn range(base: &str, branch: &str) -> Option<RangeSpec> {
    Some(RangeSpec {
        base: base.into(),
        branch: branch.into(),
    })
}

#[test]
fn rev_set_args_all_scope_excludes_kira_namespace() {
    let spec = WalkSpec {
        scope: Scope::All,
        ..WalkSpec::default()
    };
    assert_eq!(walk(spec), ["--exclude=refs/kira/*", "--all"]);
}

#[test]
fn rev_set_args_unset_scope_behaves_like_all() {
    assert_eq!(
        walk(WalkSpec::default()),
        ["--exclude=refs/kira/*", "--all"]
    );
}

#[test]
fn rev_set_args_exclude_stash_adds_exclude_stash_before_all() {
    let spec = WalkSpec {
        exclude_stash: true,
        ..WalkSpec::default()
    };
    assert_eq!(
        walk(spec),
        ["--exclude=refs/kira/*", "--exclude=refs/stash", "--all"]
    );
}

#[test]
fn rev_set_args_head_scope_never_excludes() {
    let spec = WalkSpec {
        scope: Scope::Head,
        exclude_stash: true,
        ..WalkSpec::default()
    };
    assert_eq!(walk(spec), ["HEAD"]);
}

#[test]
fn rev_set_args_range_never_excludes() {
    let spec = WalkSpec {
        range: range("main", "topic"),
        exclude_stash: true,
        ..WalkSpec::default()
    };
    assert_eq!(walk(spec), ["main..topic"]);
}

#[test]
fn rev_set_args_include_stash_shas_append_after_excludes() {
    let spec = WalkSpec {
        include_stash: true,
        stash_shas: vec!["deadbeef".into()],
        ..WalkSpec::default()
    };
    assert_eq!(walk(spec), ["--exclude=refs/kira/*", "--all", "deadbeef"]);
}

#[test]
fn log_scan_args_differ_from_log_session_args_in_exactly_one_token() {
    let spec = WalkSpec::default();
    let (session, scan) = (log_session_args(&spec), log_scan_args(&spec));
    assert_eq!(session.len(), scan.len());
    let differing: Vec<_> = session.iter().zip(&scan).filter(|(a, b)| a != b).collect();
    assert_eq!(differing.len(), 1);
    assert_eq!(*differing[0].0, *format!("--format={LOG_FORMAT}"));
    assert_eq!(*differing[0].1, *format!("--format={SCAN_FORMAT}"));
}

#[test]
fn log_scan_args_use_the_same_walk_args_call_as_log_session_args() {
    let spec = WalkSpec {
        range: range("main", "feature"),
        ..WalkSpec::default()
    };
    assert!(log_scan_args(&spec).ends_with(&walk_args(&spec)));
}

fn parse_fixture(path: &str) -> Vec<CommitRecord> {
    let mut grouper = FieldGrouper::new(FIELD_COUNT);
    let groups = grouper.push(records(path));
    assert!(grouper.flush().is_empty(), "{path}: ungrouped fields");
    groups
        .iter()
        .map(|g| parse_log_record(g).unwrap())
        .collect()
}

fn decoration(kind: DecorationRefKind, name: &str, is_head: bool) -> DecorationRef {
    DecorationRef {
        kind,
        name: name.into(),
        is_head,
        index: 0,
    }
}

#[test]
fn log_generated_topologies() {
    let linear = parse_fixture("log/linear.bin");
    assert_eq!(linear.len(), 3);
    assert!(linear.iter().all(|r| r.parents.len() <= 1));
    assert_eq!(linear[0].sha, "2df820c2aa5af864e4c4a77aa8d5ea8e31331c79");
    assert_eq!(
        linear[0].decoration,
        [decoration(DecorationRefKind::BRANCH, "main", true)]
    );
    assert!(linear[2].parents.is_empty());

    let branchy = parse_fixture("log/branchy.bin");
    assert_eq!(branchy.len(), 4);
    assert_eq!(branchy[0].parents.len(), 2);
    assert_eq!(branchy[0].decoration.len(), 1);
    assert_eq!(branchy[0].decoration[0].kind, DecorationRefKind::BRANCH);
    assert!(branchy[0].decoration[0].is_head);
    let has = |kind: DecorationRefKind, name: &str| {
        branchy
            .iter()
            .flat_map(|r| &r.decoration)
            .any(|d| d.kind == kind && d.name == name)
    };
    assert!(has(DecorationRefKind::BRANCH, "feature"));
    assert!(has(DecorationRefKind::TAG, "v1.0"));

    let criss_cross = parse_fixture("log/crissCross.bin");
    assert!(criss_cross.iter().all(|r| r.parents.len() <= 2));
    assert_eq!(
        criss_cross.iter().filter(|r| r.parents.len() == 2).count(),
        2
    );

    let octopus = parse_fixture("log/octopus.bin");
    assert_eq!(octopus.len(), 4);
    assert_eq!(octopus[0].parents.len(), 3);
}

#[test]
fn log_hand_authored_edge_cases() {
    let one = |path: &str| {
        let mut records = parse_fixture(path);
        assert_eq!(records.len(), 1, "{path}");
        records.remove(0)
    };
    assert_eq!(one("handAuthored/emptySubject.bin").subject, "");
    assert_eq!(
        one("handAuthored/crlfSubject.bin").subject,
        "Sub\rject line"
    );
    let delimiter = one("handAuthored/subjectWith0x1f.bin");
    assert_eq!(delimiter.subject, "Weird\u{1f}Subject");
    assert!(!delimiter.sha.is_empty() && delimiter.parents.is_empty());
    assert_eq!(
        one("handAuthored/fullDecoration.bin").decoration,
        [
            decoration(DecorationRefKind::BRANCH, "main", true),
            decoration(DecorationRefKind::TAG, "v2.0", false),
            decoration(DecorationRefKind::STASH, "", false),
            decoration(DecorationRefKind::REMOTE_BRANCH, "origin/main", false),
            decoration(DecorationRefKind::BRANCH, "other-branch", false),
        ]
    );
    // A `--depth 1` clone's boundary commit carries a bare "grafted" word.
    assert_eq!(
        one("log/shallowGrafted.bin").decoration,
        [
            decoration(DecorationRefKind::BRANCH, "main", true),
            decoration(DecorationRefKind::REMOTE_BRANCH, "origin/main", false),
        ]
    );
}

#[test]
fn parse_decoration_unrecognised_bare_token_ignored() {
    let record = parse_log_record(&[
        "deadbeef",
        "",
        "Name",
        "e@x",
        "1",
        "Name",
        "e@x",
        "1",
        "grafted, HEAD -> refs/heads/main, replaced",
        "subject",
    ])
    .unwrap();
    assert_eq!(
        record.decoration,
        [decoration(DecorationRefKind::BRANCH, "main", true)]
    );
}

fn scan(subject: &str, body: &str) -> ScanRecord {
    parse_scan_record(&[
        "abc123",
        "",
        "Ada",
        "ada@example.com",
        "1700000000",
        "Bea",
        "bea@example.com",
        "1700000100",
        "",
        subject,
        body,
    ])
    .unwrap()
}

#[test]
fn parse_scan_record_cases() {
    let identity = |name: &str, email: &str, timestamp| CommitIdentity {
        name: name.into(),
        email: email.into(),
        timestamp,
    };
    assert_eq!(
        scan("subject line", "first paragraph\n\nsecond paragraph\n"),
        ScanRecord {
            sha: "abc123".into(),
            subject: "subject line".into(),
            body: "first paragraph\n\nsecond paragraph".into(),
            author: identity("Ada", "ada@example.com", 1_700_000_000),
            committer: identity("Bea", "bea@example.com", 1_700_000_100),
        }
    );
    for (body, want) in [
        (
            "body with a stray \u{1f} byte in it\n",
            "body with a stray \u{1f} byte in it",
        ),
        ("", ""),
        ("line one\n\n", "line one\n"),
        ("line one\r\nline two\r\n", "line one\r\nline two\r"),
    ] {
        assert_eq!(scan("subject", body).body, want);
    }
    assert!(parse_scan_record(&["abc123", "", "Ada"]).is_err());
    let dropped = parse_scan_record(&[
        "deadbeef",
        "parent1 parent2",
        "Ada",
        "ada@example.com",
        "1700000000",
        "Bea",
        "bea@example.com",
        "1700000100",
        "HEAD -> main, tag: v1.0",
        "the subject",
        "the body\n",
    ])
    .unwrap();
    assert_eq!(
        (&*dropped.sha, &*dropped.subject, &*dropped.body),
        ("deadbeef", "the subject", "the body")
    );
}

#[test]
fn scan_format_field_count() {
    assert_eq!(SCAN_FORMAT.matches("%x00").count() + 1, SCAN_FIELD_COUNT);
}
