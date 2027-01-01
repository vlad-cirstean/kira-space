use serde::Deserialize;

use crate::testing::{Probe, probe};
use crate::{Decode, Problem, Rule};

#[derive(Deserialize)]
struct Answer {
    source: String,
    line: i64,
    path: String,
    message: String,
}

#[test]
fn problems_are_those_of_go() {
    let answers: Vec<Answer> =
        serde_json::from_str(include_str!("../../testdata/problems.json")).unwrap();
    let schema = probe(Vec::new());
    for want in answers {
        let problem = schema
            .decode("probe.yaml", want.source.as_bytes())
            .expect_err(&want.source);
        // Each parser words a syntax error itself.
        let syntax = want.message.contains("syntax");
        assert_eq!(
            (problem.line, &problem.path),
            (want.line, &want.path),
            "{:?}: {}",
            want.source,
            problem.message
        );
        if syntax {
            assert!(problem.message.contains("syntax"), "{}", problem.message);
        } else {
            assert_eq!(problem.message, want.message, "{:?}", want.source);
        }
    }
}

#[test]
fn rules_run_after_the_schema_and_take_their_line() {
    let rule = Rule::<Probe> {
        doc: "name must not be reserved.",
        check: Box::new(|value, _| {
            (value.name == "reserved").then(|| Problem {
                line: 0,
                col: 0,
                path: "/name".to_owned(),
                message: "name is reserved.".to_owned(),
            })
        }),
    };
    let schema = probe(vec![rule]);
    let value = schema
        .decode("probe.yaml", b"name: a\ntarget:\n  url: x\n")
        .unwrap();
    assert_eq!(value.name, "a");
    let problem = schema
        .decode("probe.yaml", b"# c\nname: reserved\ntarget:\n  url: x\n")
        .unwrap_err();
    assert_eq!(problem.line, 2);
}

#[test]
fn reference_fields() {
    let schema = probe(Vec::new());
    let decode = |text: &str| schema.decode("probe.yaml", text.as_bytes());
    let literal =
        decode("name: a\ntarget:\n  url: ${HOST}/x $${ok}\n  headers:\n    auth: Bearer abc123\n")
            .unwrap_err();
    assert_eq!(literal.line, 5);
    assert!(!literal.message.contains("abc123"));
    assert_eq!(
        decode("name: a\ntarget:\n  url: ${bad name}\n")
            .unwrap_err()
            .line,
        3
    );
    decode("name: a\ntarget:\n  url: ${HOST}\n  headers:\n    auth: ${secret:tok}\n").unwrap();
}
