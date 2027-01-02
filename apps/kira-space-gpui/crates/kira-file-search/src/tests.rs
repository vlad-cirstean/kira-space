//! The search and the find over real folders.

use std::fs;
use std::path::Path;

use crate::{
    FileMatches, MAX_MATCHES, MAX_MATCHES_PER_FILE, Query, SearchError, Stats, find, search,
    validate,
};
use kira_files::{Policy, Service};
use nix::sys::stat::Mode;
use nix::unistd::mkfifo;
use serde::Deserialize;
use tokio_util::sync::CancellationToken;

fn rooted(root: &Path) -> Service {
    Service::new(Policy {
        root: Some(root.to_owned()),
        existing: true,
        ..Policy::default()
    })
    .unwrap()
}

fn literal(text: &str) -> Query {
    Query {
        query: text.into(),
        case_sensitive: true,
        ..Query::default()
    }
}

fn run(files: &Service, query: &Query) -> (Stats, Vec<FileMatches>) {
    let mut found = Vec::new();
    let stats = search(files, query, &CancellationToken::new(), |f| found.push(f)).unwrap();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    (stats, found)
}

fn one_file(content: &[u8], query: &str) -> (Stats, Vec<FileMatches>) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("f"), content).unwrap();
    run(&rooted(dir.path()), &literal(query))
}

const KEPT: usize = 8;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    query: String,
    regex: bool,
    case_sensitive: bool,
    whole_word: bool,
    error: bool,
    skipped: usize,
    files: Vec<Answer>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Answer {
    path: String,
    matches: Vec<Line>,
    truncated: bool,
    /// All matches; `matches` holds the first [`KEPT`].
    count: usize,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Line {
    line: usize,
    column: usize,
    end_column: usize,
    preview: String,
    preview_match_start: usize,
    preview_match_end: usize,
    truncated_start: bool,
    truncated_end: bool,
}

/// `testdata/answers.json` is what the Go search answered over `testdata/tree` for each query.
#[test]
fn the_answers_are_the_references() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    let cases: Vec<Case> =
        serde_json::from_slice(&fs::read(data.join("answers.json")).unwrap()).unwrap();
    let files = rooted(&data.join("tree"));
    let mut wrong = Vec::new();
    for case in cases {
        let query = Query {
            query: case.query,
            regex: case.regex,
            case_sensitive: case.case_sensitive,
            whole_word: case.whole_word,
        };
        if case.error {
            if validate(&query).is_ok() {
                wrong.push(format!("{query:?}: accepted"));
            }
            continue;
        }
        if let Err(error) = validate(&query) {
            wrong.push(format!("{query:?}: {error}"));
            continue;
        }
        let (stats, found) = run(&files, &query);
        let found: Vec<Answer> = found
            .into_iter()
            .map(|f| Answer {
                path: f.path,
                count: f.matches.len(),
                matches: f
                    .matches
                    .into_iter()
                    .take(KEPT)
                    .map(|m| Line {
                        line: m.line,
                        column: m.column,
                        end_column: m.end_column,
                        preview: m.preview,
                        preview_match_start: m.preview_match_start,
                        preview_match_end: m.preview_match_end,
                        truncated_start: m.truncated_start,
                        truncated_end: m.truncated_end,
                    })
                    .collect(),
                truncated: f.truncated,
            })
            .collect();
        if found != case.files || stats.files_skipped != case.skipped {
            let spots = |files: &[Answer]| {
                files
                    .iter()
                    .flat_map(|f| {
                        f.matches
                            .iter()
                            .map(|m| (&*f.path, m.line, m.column, m.end_column))
                    })
                    .map(|spot| format!("{spot:?}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            wrong.push(format!(
                "{query:?}: skipped {}/{}\n got {}\nwant {}",
                stats.files_skipped,
                case.skipped,
                spots(&found),
                spots(&case.files)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn columns_count_utf16_units() {
    let (_, found) = one_file("€x\n😀x\n".as_bytes(), "x");
    let spots: Vec<_> = found[0]
        .matches
        .iter()
        .map(|m| (m.line, m.column))
        .collect();
    assert_eq!(spots, [(1, 2), (2, 3)]);
}

#[test]
fn a_file_lists_no_more_than_its_cap() {
    let (stats, found) = one_file("x\n".repeat(MAX_MATCHES_PER_FILE + 50).as_bytes(), "x");
    assert!(found[0].truncated && !stats.truncated);
    assert_eq!(found[0].matches.len(), MAX_MATCHES_PER_FILE);
}

#[test]
fn a_binary_file_or_one_endless_line_is_skipped_whole() {
    let nul_early = format!("TARGET\n\0{}", "filler\n".repeat(100));
    let nul_on_match = format!("TARGET\n{}TARGET\0\n", "filler line\n".repeat(1_000));
    let long_line = format!("TARGET\n{}\n", "x".repeat((1 << 20) + 1));
    let huge = format!("TARGET\n{}", "filler line\n".repeat(700_000));
    for content in [nul_early, nul_on_match, long_line, huge] {
        let (stats, found) = one_file(content.as_bytes(), "TARGET");
        assert_eq!(
            (stats.files_skipped, found.len()),
            (1, 0),
            "{}",
            content.len()
        );
    }
}

#[test]
fn a_pipe_is_skipped_without_opening_it() {
    let dir = tempfile::tempdir().unwrap();
    mkfifo(&dir.path().join("pipe"), Mode::S_IRWXU).unwrap();
    let (stats, found) = run(&rooted(dir.path()), &literal("x"));
    assert_eq!((stats.files_skipped, found.len()), (1, 0));
}

fn many_files(count: usize, content: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..count {
        fs::write(dir.path().join(format!("f{i:04}")), content).unwrap();
    }
    dir
}

#[test]
fn the_run_stops_at_its_match_limit() {
    let content = "x\n".repeat(MAX_MATCHES_PER_FILE);
    let dir = many_files(MAX_MATCHES / MAX_MATCHES_PER_FILE + 30, &content);
    let (stats, found) = run(&rooted(dir.path()), &literal("x"));
    assert!(stats.truncated);
    assert_eq!(stats.matches, MAX_MATCHES);
    assert_eq!(found.len(), MAX_MATCHES / MAX_MATCHES_PER_FILE);
}

/// Returning at all shows no walker or reader was left blocked: the threads are scoped.
#[test]
fn a_cancel_ends_a_search_whose_readers_are_busy() {
    let dir = many_files(500, &"x\n".repeat(2_000));
    let cancel = CancellationToken::new();
    let mut seen = 0;
    let stats = search(&rooted(dir.path()), &literal("x"), &cancel, |_| {
        seen += 1;
        cancel.cancel();
    })
    .unwrap();
    assert_eq!((seen, stats.files_scanned), (1, 1));
}

#[test]
fn a_query_is_refused_before_anything_is_read() {
    assert!(matches!(
        validate(&literal("")),
        Err(SearchError::EmptyQuery)
    ));
    let bad = Query {
        query: "(".into(),
        regex: true,
        ..Query::default()
    };
    let error = validate(&bad).unwrap_err();
    assert!(
        error.to_string().starts_with("invalid pattern: "),
        "{error}"
    );
}

#[test]
fn find_matches_base_names_in_any_case_and_composition() {
    let dir = tempfile::tempdir().unwrap();
    // The folder is decomposed on disk, the query composed.
    fs::create_dir(dir.path().join("Cafe\u{301}")).unwrap();
    fs::write(dir.path().join("Cafe\u{301}/menu.txt"), "").unwrap();
    fs::write(dir.path().join("other"), "").unwrap();
    let files = rooted(dir.path());

    let found = find(&files, "CAF\u{c9}", &CancellationToken::new()).unwrap();

    let paths: Vec<_> = found.paths.iter().map(|p| (&*p.path, p.dir)).collect();
    assert_eq!(paths, [("Cafe\u{301}", true)]);
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(
        find(&files, "a", &cancel),
        Err(SearchError::Cancelled)
    ));
}
