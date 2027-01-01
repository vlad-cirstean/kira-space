//! The preview's split into literal text and values.

use crate::registry::records::{RebaseStackVar, RebaseVars, StepSentBackVars};
use crate::{Defaults, Source as _, entry, render_parts};
use kira_wire::llmprompts::Part;
use serde::Serialize;

fn parts(id: &str, vars: &impl Serialize, text: Option<&str>) -> Vec<Part> {
    let texts = |at: &str| match text {
        Some(text) if at == id => text.to_owned(),
        _ => Defaults.resolve(at).text,
    };
    let vars = serde_json::to_value(vars).unwrap();
    render_parts(entry(id).unwrap(), &texts, &vars).unwrap()
}

fn literal(text: &str) -> Part {
    Part {
        text: text.into(),
        ..Part::default()
    }
}

fn value(var: &str, value: &str) -> Part {
    Part {
        var: var.into(),
        value: value.into(),
        ..Part::default()
    }
}

fn sent_back(step: &str, reason: &str) -> StepSentBackVars {
    StepSentBackVars {
        step: step.into(),
        reason: reason.into(),
    }
}

#[test]
fn values_are_marked() {
    let got = parts("ade.step.sentBack", &sent_back("Verify", "red"), None);
    assert_eq!(
        got,
        [
            literal("Step "),
            value("Step", "Verify"),
            literal(" is back with you: "),
            value("Reason", "red"),
            literal(". Fix it, then call state step.finish again."),
        ]
    );
}

#[test]
fn an_empty_value_and_a_marker_in_a_value_are_not_marked() {
    let vars = sent_back("", "a\u{fdd0}b\u{fdd2}");
    let got = parts("ade.step.sentBack", &vars, None);
    // The stripped value no longer matches the plain render, so nothing is marked.
    assert!(matches!(got.as_slice(), [part] if part.var.is_empty()));
}

#[test]
fn a_nested_value_is_named_by_its_path() {
    let vars = RebaseVars {
        onto: "origin/main".into(),
        stack: vec![RebaseStackVar {
            name: "a".into(),
            worktree: "/w/a".into(),
            parent_ref: "origin/main".into(),
            ..RebaseStackVar::default()
        }],
        ..RebaseVars::default()
    };
    let got = parts("ade.rebase.prompt", &vars, None);
    assert!(got.contains(&value("Stack.Worktree", "/w/a")));
}

#[test]
fn a_text_that_reads_a_value_is_not_marked() {
    let text = r#"{{if eq .Step "Verify"}}same{{else}}other{{end}}"#;
    let got = parts("ade.step.sentBack", &sent_back("Verify", ""), Some(text));
    assert_eq!(got, [literal("same")]);
}
