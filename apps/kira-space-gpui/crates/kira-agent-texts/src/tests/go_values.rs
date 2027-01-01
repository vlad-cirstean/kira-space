//! Against values the Go package gave.

use std::collections::BTreeMap;

use crate::{
    Defaults, Source as _, entries, entry, render, render_example, render_parts, validate_changes,
    validate_text,
};
use kira_wire::llmprompts::{Part, Problem};
use serde::Deserialize;
use serde_json::Value as Json;

fn default_text(id: &str) -> String {
    Defaults.resolve(id).text
}

#[derive(Deserialize)]
struct Golden {
    name: String,
    id: String,
    vars: Json,
    text: String,
}

#[test]
fn golden_texts_render_as_go() {
    let cases: Vec<Golden> =
        serde_json::from_str(include_str!("../../testdata/go/golden.json")).unwrap();
    assert_eq!(cases.len(), 26);
    let mut wrong = Vec::new();
    for case in cases {
        let entry = entry(&case.id).unwrap();
        let got = render(&Defaults, entry, &case.vars);
        if got != case.text {
            wrong.push(format!(
                "{}\n got: {got:?}\nwant: {:?}",
                case.name, case.text
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Recorded {
    id: String,
    kind: String,
    apps: Vec<String>,
    parent: String,
    field: String,
    name: String,
    title_key: String,
    purpose_key: String,
    used_by_key: String,
    applies: String,
    required_fragments: Option<Vec<String>>,
    default: String,
    literal: bool,
    vars: Vec<RecordedVar>,
    example: Json,
    rendered: String,
    parts: Vec<Part>,
}

#[derive(Deserialize)]
struct RecordedVar {
    name: String,
    required: bool,
}

/// An empty list reads `null` in Go.
fn nil_lists(value: Json) -> Json {
    match value {
        Json::Array(list) if list.is_empty() => Json::Null,
        Json::Array(list) => list.into_iter().map(nil_lists).collect(),
        Json::Object(map) => {
            Json::Object(map.into_iter().map(|(k, v)| (k, nil_lists(v))).collect())
        }
        other => other,
    }
}

#[test]
fn registry_is_complete_and_renders_as_go() {
    let recorded: Vec<Recorded> =
        serde_json::from_str(include_str!("../../testdata/go/registry.json")).unwrap();
    let ids: Vec<&str> = entries().iter().map(|e| e.id).collect();
    let wanted: Vec<&str> = recorded.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, wanted);
    for (entry, want) in entries().iter().zip(&recorded) {
        let apps: Vec<String> = entry
            .apps
            .iter()
            .map(|app| format!("{app:?}").to_lowercase())
            .collect();
        assert_eq!(
            (
                &*entry.kind.0,
                apps,
                entry.parent,
                entry.field,
                entry.name,
                entry.title_key.as_str(),
                entry.purpose_key.as_str(),
                entry.used_by_key.as_str(),
                &*entry.applies.0,
                entry.required_fragments.to_vec(),
                entry.default,
                entry.is_literal(),
            ),
            (
                want.kind.as_str(),
                want.apps.clone(),
                want.parent.as_str(),
                want.field.as_str(),
                want.name.as_str(),
                want.title_key.as_str(),
                want.purpose_key.as_str(),
                want.used_by_key.as_str(),
                want.applies.as_str(),
                want.required_fragments
                    .iter()
                    .flatten()
                    .map(String::as_str)
                    .collect(),
                want.default.as_str(),
                want.literal,
            ),
            "{}",
            want.id
        );
        let vars: Vec<(&str, bool)> = entry
            .vars
            .fields
            .iter()
            .map(|f| (f.name, f.required))
            .collect();
        let want_vars: Vec<(&str, bool)> = want
            .vars
            .iter()
            .map(|v| (v.name.as_str(), v.required))
            .collect();
        assert_eq!(vars, want_vars, "{}", want.id);
        assert_eq!(nil_lists((entry.example)()), want.example, "{}", want.id);
        assert_eq!(
            render_example(entry).as_deref(),
            Some(want.rendered.as_str()),
            "{}",
            want.id
        );
        let parts = render_parts(entry, &default_text, &(entry.example)()).unwrap();
        assert_eq!(parts, want.parts, "{}", want.id);
    }
}

#[test]
fn every_default_is_a_valid_text() {
    for entry in entries() {
        assert_eq!(
            validate_text(entry.id, entry.default, &default_text),
            Vec::<Problem>::new(),
            "{}",
            entry.id
        );
    }
}

#[derive(Deserialize)]
struct Odd {
    id: String,
    text: String,
    problems: Option<Vec<Problem>>,
    rendered: Option<String>,
    parts: Option<Vec<Part>>,
}

/// Where the library differs from Go. Each is found by a piece of the text.
#[derive(Clone, Copy)]
enum Differs {
    /// Refused by both, in other words or without the place.
    Wording,
    /// Taken by Go, refused here.
    Refused,
    /// Taken by both, printed differently.
    Printed,
    /// A text with bytes a `String` cannot hold.
    Impossible,
}

const DIFFERS: &[(&str, Differs)] = &[
    // `%q` leaves the markers readable here, so the preview still marks the values.
    ("printf \"%q\"", Differs::Printed),
    // `urlquery` takes one argument only.
    ("urlquery", Differs::Refused),
    // A record prints as a map.
    ("{{.Files}}", Differs::Printed),
    ("{{nil}}", Differs::Wording),
    ("{{if nil}}", Differs::Wording),
    ("{{index .Step 99}}", Differs::Wording),
    ("{{index .Stack 5}}", Differs::Wording),
    ("{{inc .Step}}", Differs::Wording),
    ("{{join .Step", Differs::Wording),
    ("{{if}}", Differs::Wording),
    ("\"abc }}", Differs::Wording),
    ("{{template \"ade.repoLine\"}}", Differs::Wording),
    ("a\u{fffd}b", Differs::Impossible),
];

#[test]
fn odd_texts_are_judged_as_go() {
    let cases: Vec<Odd> = serde_json::from_str(include_str!("../../testdata/go/odd.json")).unwrap();
    let mut wrong = Vec::new();
    for case in cases {
        let entry = entry(&case.id).unwrap();
        let differs = DIFFERS
            .iter()
            .find(|(piece, _)| case.text.contains(piece))
            .map(|(_, differs)| *differs);
        let problems = validate_text(&case.id, &case.text, &default_text);
        let want = case.problems.unwrap_or_default();
        let judged = match differs {
            None | Some(Differs::Printed) => problems == want,
            Some(Differs::Wording) => problems.len() == want.len(),
            Some(Differs::Refused) => want.is_empty() && problems.len() == 1,
            Some(Differs::Impossible) => true,
        };
        if !judged {
            wrong.push(format!(
                "{} {:?}\n got: {problems:?}\nwant: {want:?}",
                case.id, case.text
            ));
        }
        let (Some(rendered), Some(parts)) = (case.rendered, case.parts) else {
            continue;
        };
        if differs.is_some() {
            continue;
        }
        let texts = |id: &str| {
            if id == case.id {
                case.text.clone()
            } else {
                default_text(id)
            }
        };
        match render_parts(entry, &texts, &(entry.example)()) {
            Ok(got) if got == parts => {}
            got => wrong.push(format!(
                "{} {:?} renders\n got: {got:?}\nwant: {rendered:?} {parts:?}",
                case.id, case.text
            )),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[derive(Deserialize)]
struct Change {
    changed: BTreeMap<String, String>,
    problems: Option<Vec<Problem>>,
}

#[test]
fn a_change_is_judged_with_its_includers() {
    let cases: Vec<Change> =
        serde_json::from_str(include_str!("../../testdata/go/changes.json")).unwrap();
    for case in cases {
        assert_eq!(
            validate_changes(&case.changed, &default_text),
            case.problems.unwrap_or_default(),
            "{:?}",
            case.changed
        );
    }
}
