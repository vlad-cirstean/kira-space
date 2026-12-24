//! The vectors of `packages/api-core/test/http-raw-*.spec.ts`.

use kira_studio::api::request::{BodyMode, HttpState, Row};
use kira_wire::model::SavedHeader;

use super::{generate, merge_headers, parse};
use crate::curl::WarningKind;

const ORIGIN: &str = "https://api.example.com/v1/orders?a=1";

fn row(name: &str, value: &str, enabled: bool, description: &str) -> Row {
    Row {
        name: name.to_owned(),
        value: value.to_owned(),
        enabled,
        description: description.to_owned(),
    }
}

#[test]
fn a_generated_code_body_parses_back() {
    let state = HttpState {
        method: "POST".to_owned(),
        url: "https://{{base_url}}/v2/orders".to_owned(),
        headers: vec![
            row("X-Trace", "{{$guid}}", true, ""),
            row("x-trace", "second-row", true, ""),
            row("Content-Type", "application/json", true, ""),
        ],
        body_mode: BodyMode::Code,
        code: "{\"id\": \"{{token}}\"}".to_owned(),
        ..HttpState::default()
    };
    let parsed = parse(&generate(&state), ORIGIN).expect("parses");
    assert_eq!(parsed.method, "POST");
    assert_eq!(parsed.url, "https://{{base_url}}/v2/orders");
    assert_eq!(parsed.body_mode, BodyMode::Code);
    assert_eq!(parsed.code_language, "json");
    assert_eq!(parsed.code, state.code);
    let names: Vec<_> = parsed.headers.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["X-Trace", "x-trace", "Content-Type"]);
}

#[test]
fn a_target_replaces_the_url_unless_it_is_a_path() {
    for (line, url) in [
        ("GET /a HTTP/2", "https://api.example.com/a"),
        (
            "GET /v2/health HTTP/1.1",
            "https://api.example.com/v2/health",
        ),
        ("GET https://other.test/x HTTP/1.1", "https://other.test/x"),
        (
            "GET {{base_url}}/v2/orders HTTP/1.1",
            "{{base_url}}/v2/orders",
        ),
    ] {
        let parsed = parse(&format!("{line}\n\n"), ORIGIN).expect("parses");
        assert_eq!(parsed.url, url);
    }
}

#[test]
fn the_content_type_picks_the_body_mode() {
    for (content_type, language) in [
        ("application/json", Some("json")),
        ("application/xml", Some("xml")),
        ("text/xml", Some("xml")),
        ("text/html", Some("html")),
        ("application/javascript", Some("javascript")),
        ("application/x-www-form-urlencoded", None),
        ("text/plain", None),
    ] {
        let text = format!("POST /x HTTP/1.1\nContent-Type: {content_type}\n\nsome-body-text");
        let parsed = parse(&text, ORIGIN).expect("parses");
        match language {
            Some(language) => {
                assert_eq!(
                    (parsed.body_mode, parsed.code_language),
                    (BodyMode::Code, language)
                );
                assert_eq!(parsed.code, "some-body-text");
            }
            None => assert_eq!(
                (parsed.body_mode, parsed.body.as_str()),
                (BodyMode::Raw, "some-body-text")
            ),
        }
    }
}

#[test]
fn length_is_dropped_and_chunked_kept_with_a_warning() {
    let parsed = parse(
        "POST /x HTTP/1.1\nContent-Length: 999\nX-Real: yes\n\nbody",
        ORIGIN,
    )
    .expect("parses");
    assert_eq!(parsed.headers.len(), 1);
    assert_eq!(parsed.warnings[0].kind, WarningKind::ContentLengthDropped);
    let parsed = parse(
        "POST /x HTTP/1.1\nTransfer-Encoding: chunked\n\nbody",
        ORIGIN,
    )
    .expect("parses");
    assert_eq!(parsed.headers.len(), 1);
    assert_eq!(
        parsed.warnings[0].kind,
        WarningKind::ChunkedTransferEncoding
    );
}

#[test]
fn broken_text_is_refused() {
    for text in [
        "GET /x HTTP/1.1\nX-A: one\n two\n\n",
        "FETCH /x HTTP/1.1\n\n",
        "GET \n\n",
        "GET /x HTTP/1.1\nNotAHeader\n\n",
        "GET",
    ] {
        assert!(parse(text, ORIGIN).is_err(), "{text:?}");
    }
}

#[test]
fn an_unedited_apply_keeps_every_row() {
    let original = vec![
        row("", "", false, "blank"),
        row("X-On", "1", true, "kept note"),
        row("X-Off", "2", false, ""),
        row("X-On", "1", true, "second"),
    ];
    let parsed: Vec<SavedHeader> = [("X-On", "1"), ("X-On", "1")]
        .map(|(name, value)| SavedHeader {
            name: name.to_owned(),
            value: value.to_owned(),
            enabled: true,
            description: String::new(),
        })
        .into();
    assert_eq!(merge_headers(&original, &parsed), original);
}
