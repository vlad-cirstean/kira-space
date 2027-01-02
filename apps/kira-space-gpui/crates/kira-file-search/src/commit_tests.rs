//! The toggle table, the field order, the sha-prefix arm and the dialect.

use super::*;

fn compile(text: &str, case_sensitive: bool, whole_word: bool, regex: bool) -> Compiled {
    let query = CommitQuery {
        text,
        case_sensitive,
        whole_word,
        regex,
    };
    match compile_commit_query(query) {
        CompiledQuery::Ok(compiled) => compiled,
        other => panic!("expected an ok query, got {other:?}"),
    }
}

fn plain(text: &str) -> Compiled {
    compile(text, false, false, false)
}

const WIDGET: &str = "Fix the widget cache";
const WIDGETS: &str = "add WIDGETS to the list";
const SUB: &str = "subwidgetary refactor noted";
const UNRELATED: &str = "unrelated change to build config";
// Split so the colour guard does not read a change request number as a hex colour.
const NUMBER: &str = concat!("#", "123");
const HASH: &str = "fix (#123) parsing bug";

#[test]
fn toggles_decide_which_subjects_match() {
    type Row<'a> = (&'a str, bool, bool, bool, &'a [&'a str], &'a [&'a str]);
    let table: [Row; 10] = [
        (
            "widget",
            false,
            false,
            false,
            &[WIDGET, WIDGETS, SUB],
            &[UNRELATED],
        ),
        ("widget", true, false, false, &[WIDGET, SUB], &[WIDGETS]),
        ("widget", false, true, false, &[WIDGET], &[SUB, WIDGETS]),
        ("WIDGETS", true, true, false, &[WIDGETS], &[WIDGET]),
        ("wid.et", false, false, false, &["a wid.et"], &[WIDGET]),
        (
            "wid(get|ening)",
            false,
            false,
            true,
            &[WIDGET],
            &[UNRELATED],
        ),
        ("WIDGET", true, false, true, &[WIDGETS], &[WIDGET]),
        ("widget", false, true, true, &[WIDGET, "widget-ish"], &[SUB]),
        ("foo|foobar", false, true, true, &["foobar"], &["foobarbaz"]),
        (
            NUMBER,
            false,
            true,
            false,
            &[HASH],
            &["fix (#1234)", WIDGET],
        ),
    ];
    for (text, case, word, regex, matches, others) in table {
        let compiled = compile(text, case, word, regex);
        for subject in matches {
            assert!(compiled.pattern.is_match(subject), "{text} {subject}");
        }
        for subject in others {
            assert!(!compiled.pattern.is_match(subject), "{text} {subject}");
        }
    }
    let invalid = CommitQuery {
        text: "foo(",
        regex: true,
        ..CommitQuery::default()
    };
    assert!(matches!(compile_commit_query(invalid), CompiledQuery::Invalid(m) if !m.is_empty()));
    assert!(plain("foo(").pattern.is_match("a foo( b"));
    assert!(matches!(
        compile_commit_query(CommitQuery::default()),
        CompiledQuery::Empty
    ));
}

#[test]
fn lookaround_and_back_references_are_read() {
    let cases = [
        ("needle(?= in)", "needle in haystack", true),
        ("(?<=Zed )Zebra", "Zed Zebra", true),
        (r"\b(\w+) \1\b", "so again again now", true),
        ("a.b", "a\nb", false),
        (r"a\sb", "a\u{a0}b", true),
    ];
    for (text, subject, want) in cases {
        let compiled = compile(text, false, false, true);
        assert_eq!(compiled.pattern.is_match(subject), want, "{text}");
    }
}

#[test]
fn fields_come_in_order_and_an_empty_body_never_matches() {
    let all = CommitFields {
        sha: "x000000000000000000000000000000000000000",
        subject: "x",
        body: "x",
        author_name: "x",
        author_email: "x",
        committer_name: "x",
        committer_email: "x",
    };
    let names: Vec<&str> = match_commit_fields(all, &plain("x"))
        .into_iter()
        .map(SearchField::as_str)
        .collect();
    assert_eq!(
        names,
        [
            "subject",
            "body",
            "authorName",
            "authorEmail",
            "committerName",
            "committerEmail"
        ]
    );
    let empty = CommitFields {
        subject: "no such letter here",
        ..CommitFields::default()
    };
    let any = compile("q*", false, false, true);
    assert!(!match_commit_fields(empty, &any).contains(&SearchField::Body));
}

#[test]
fn the_sha_prefix_needs_four_hex_digits() {
    let sha = format!("218224{}", "a".repeat(34));
    let fields = CommitFields {
        sha: &sha,
        subject: "chore: bump deps",
        body: "Renames the internal Zebra module.",
        author_email: "alice@example.com",
        ..CommitFields::default()
    };
    let hits = |text| match_commit_fields(fields, &plain(text));
    assert_eq!(hits("alice@"), [SearchField::AuthorEmail]);
    assert_eq!(hits("Zebra"), [SearchField::Body]);
    assert_eq!(hits("218224"), [SearchField::Sha]);
    assert_eq!(hits("218"), []);
    assert_eq!(hits("no-such-term"), []);
    // The arm reads the raw text, in literal and expression mode alike.
    let expression = compile("ABCD", false, false, true);
    assert_eq!(expression.sha_prefix.as_deref(), Some("abcd"));
    assert_eq!(plain("widget").sha_prefix, None);
}
