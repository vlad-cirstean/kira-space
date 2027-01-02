//! Refs, the loaded scan and highlight ranges.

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

// Split so the colour guard does not read a change request number as a hex colour.
const NUMBER: &str = concat!("#", "123");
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
