use kira_git_porcelain::show::*;
use kira_wire::porcelain::CommitTrailer;

use crate::fixture;

fn shown(path: &str) -> (String, Vec<CommitTrailer>, String) {
    let (signature, trailers, body) = parse_show_body_and_signature(&fixture(path)).unwrap();
    (signature.status, trailers, body)
}

fn trailer(token: &str, value: &str) -> CommitTrailer {
    CommitTrailer {
        token: token.into(),
        value: value.into(),
    }
}

#[test]
fn parse_show_body_and_signature_trailers() {
    let (status, trailers, body) = shown("show/trailers.bin");
    assert_eq!(status, "N");
    assert_eq!(
        trailers,
        [
            trailer("Reviewed-by", "Alice <alice@example.com>"),
            trailer("Signed-off-by", "Bob <bob@example.com>"),
        ]
    );
    assert_eq!(body, "Body paragraph one.");
}

#[test]
fn parse_show_body_and_signature_signed() {
    assert_eq!(
        shown("show/signed.bin"),
        ("N".into(), Vec::new(), String::new())
    );
}

#[test]
fn parse_show_body_and_signature_empty_body() {
    let (_, trailers, body) = shown("show/emptyBody.bin");
    assert!(trailers.is_empty() && body.is_empty());
}

#[test]
fn parse_show_body_and_signature_body_is_all_trailers() {
    let (_, trailers, body) = shown("show/bodyIsAllTrailers.bin");
    assert_eq!(trailers.len(), 1);
    assert_eq!(trailers[0].token, "Signed-off-by");
    assert_eq!(body, "");
}

#[test]
fn split_trailer_block_no_trailers() {
    let body = "Just a body, no trailers, with a colon: not a trailer.";
    assert_eq!(split_trailer_block(body, &[]), body);
}

#[test]
fn split_trailer_block_last_paragraph_colon_but_not_a_trailer() {
    let body = "Body.\n\nNote: this looks like a trailer but git did not parse it as one.";
    assert_eq!(split_trailer_block(body, &[]), body);
}

const ALICE: &str = "Signed-off-by: Alice <alice@example.com>";

fn split(body: &str) -> String {
    split_trailer_block(
        body,
        &[trailer("Signed-off-by", "Alice <alice@example.com>")],
    )
}

#[test]
fn split_trailer_block_folded_continuation() {
    assert_eq!(
        split(&format!("Body.\n\n{ALICE}\n  (folded continuation line)")),
        "Body."
    );
}

#[test]
fn split_trailer_block_trailing_blank_lines() {
    assert_eq!(split(&format!("Body.\n\n{ALICE}\n\n\n")), "Body.");
}

#[test]
fn split_trailer_block_body_is_only_trailers() {
    assert_eq!(split(ALICE), "");
}
