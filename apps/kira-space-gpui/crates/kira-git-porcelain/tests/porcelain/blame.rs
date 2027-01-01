use kira_git_porcelain::blame::*;
use kira_wire::porcelain::BlameLine;

use crate::fixture;

fn parsed(path: &str) -> BlameLine {
    parse_blame_line(&fixture(path)).unwrap()
}

#[test]
fn parse_blame_line_committed() {
    let line = parsed("blame/committed.bin");
    assert!(!line.sha.is_empty() && line.sha != UNCOMMITTED_BLAME_SHA);
    assert_eq!(line.author, "Kira Fixture");
    assert_eq!(line.summary, "second commit");
    assert_ne!(line.author_time_seconds, 0);
}

#[test]
fn parse_blame_line_boundary() {
    let line = parsed("blame/boundary.bin");
    assert!(!line.sha.is_empty() && line.sha != UNCOMMITTED_BLAME_SHA);
    assert_eq!(line.summary, "first commit");
}

#[test]
fn parse_blame_line_uncommitted() {
    assert_eq!(parsed("blame/uncommitted.bin").sha, UNCOMMITTED_BLAME_SHA);
}

#[test]
fn parse_blame_line_unknown_attribute_ignored() {
    let sha = "a".repeat(40);
    let raw = format!(
        "{sha} 1 1 1\nauthor Kira Fixture\nauthor-mail <fixture@kira.test>\n\
         author-time 1609459200\nauthor-tz +0000\ncommitter Kira Fixture\n\
         summary first commit\nsome-future-attribute value nobody expects yet\n\
         filename f.txt\n\tline one\n"
    );
    assert_eq!(
        parse_blame_line(raw.as_bytes()).unwrap(),
        BlameLine {
            sha,
            author: "Kira Fixture".into(),
            author_time_seconds: 1_609_459_200,
            summary: "first commit".into(),
        }
    );
}

#[test]
fn parse_blame_line_empty_input() {
    assert!(parse_blame_line(b"").is_err());
}

#[test]
fn is_uncommitted_blame_sha_cases() {
    for (sha, want) in [
        (UNCOMMITTED_BLAME_SHA.to_owned(), true),
        ("0".repeat(64), true),
        ("0".repeat(39), false),
        ("0".repeat(41), false),
        (format!("{}a", "0".repeat(39)), false),
        (String::new(), false),
    ] {
        assert_eq!(is_uncommitted_blame_sha(&sha), want, "{sha}");
    }
}

#[test]
fn parse_blame_line_content_line_over_one_mib() {
    let raw = format!(
        "aaaa 1 1 1\nauthor Ann\nauthor-time 5\nsummary s\nfilename f\n\t{}\n",
        "x".repeat(2 << 20)
    );
    let line = parse_blame_line(raw.as_bytes()).unwrap();
    assert_eq!((&*line.author, line.author_time_seconds), ("Ann", 5));
}
