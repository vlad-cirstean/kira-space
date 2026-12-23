//! The toggle table, the sha-prefix arm and highlight ranges.

use super::*;
use crate::store::CommitRecord;

fn compile(text: &str, case_sensitive: bool, whole_word: bool, regex: bool) -> Compiled {
    let query = SearchQuery {
        text: text.into(),
        case_sensitive,
        whole_word,
        regex,
        ..SearchQuery::default()
    };
    match compile_query(&query) {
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
    let table: [Row; 8] = [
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
    let invalid = SearchQuery {
        text: "foo(".into(),
        regex: true,
        ..SearchQuery::default()
    };
    assert!(matches!(compile_query(&invalid), CompiledQuery::Invalid(m) if !m.is_empty()));
    assert!(plain("foo(").pattern.is_match("a foo( b"));
    assert!(matches!(
        compile_query(&SearchQuery::default()),
        CompiledQuery::Empty
    ));
}

#[test]
fn fields_and_the_sha_prefix() {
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
    assert_eq!(plain("ABCDEF").sha_prefix.as_deref(), Some("abcdef"));
    assert_eq!(plain("widget").sha_prefix, None);
}

#[test]
fn refs_match_names_annotations_and_change_requests() {
    let annotation = TagAnnotation {
        subject: "Release 1.0.0".into(),
        body: "Ships the new widgetorium assembly line.".into(),
        ..TagAnnotation::default()
    };
    let hits = |name, annotation, pr, text| match_ref(name, annotation, pr, &plain(text));
    assert_eq!(hits("v1.2", None, None, "v1.2"), [SearchField::RefName]);
    for text in ["widgetorium", "Release 1.0.0"] {
        assert_eq!(
            hits("v1.0.0", Some(&annotation), None, text),
            [SearchField::TagAnnotation]
        );
    }
    for text in ["123", NUMBER] {
        assert_eq!(
            hits("feature", None, Some((123, "other")), text),
            [SearchField::ChangeRequestNumber]
        );
    }
    assert_eq!(
        hits("x", None, Some((1, "Fix the widget")), "widget"),
        [SearchField::ChangeRequestTitle]
    );
    assert_eq!(
        hits("unrelated", None, Some((42, "issue 42")), "42"),
        [
            SearchField::ChangeRequestNumber,
            SearchField::ChangeRequestTitle
        ]
    );
    assert_eq!(hits("main", None, None, "no-such-term"), []);
}

#[test]
fn a_loaded_scan_caps_hits_and_reads_an_odd_prefix() {
    let records: Vec<CommitRecord> = (0..5u32)
        .map(|n| CommitRecord {
            sha: format!("abcde{n}{}", "0".repeat(34)),
            author: ("Ada".into(), "ada@example.com".into(), 0),
            subject: format!("change {n}"),
            ..CommitRecord::default()
        })
        .collect();
    let mut store = CommitStore::default();
    store.append_records(&records);
    let budget = || false;
    let by_author = search_loaded_commits(&store, &plain("Ada"), 2, budget);
    assert_eq!((by_author.total, by_author.hits.len()), (5, 2));
    assert!(by_author.truncated && by_author.complete);
    assert_eq!(
        by_author.hits[0].fields,
        [SearchField::AuthorName, SearchField::AuthorEmail]
    );
    let by_sha = search_loaded_commits(&store, &plain("abcde3"), 9, budget);
    assert_eq!(
        by_sha.hits,
        [Hit {
            row: 3,
            fields: vec![SearchField::Sha]
        }]
    );
    assert_eq!(
        search_loaded_commits(&store, &plain("abcde"), 9, budget).total,
        5
    );
}

#[test]
fn highlights_split_around_each_match() {
    let split = |text, compiled: Compiled| split_highlights(text, &compiled.pattern);
    assert_eq!(
        split("a #1 #1 b", compile("#1", false, true, false)),
        [
            ("a ", false),
            ("#1", true),
            (" ", false),
            ("#1", true),
            (" b", false)
        ]
    );
    assert_eq!(split("Widget", plain("widget")), [("Widget", true)]);
}
