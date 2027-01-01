use std::collections::HashSet;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Decode, Problem, Rule, Schema, Skip};

const SCHEMA: &[u8] = br##"{
  "type": "object",
  "additionalProperties": false,
  "required": ["name"],
  "properties": {
    "name": {"type": "string"},
    "items": {"type": "array", "items": {"$ref": "#/$defs/item"}}
  },
  "$defs": {"item": {
    "type": "object",
    "additionalProperties": false,
    "required": ["id", "name"],
    "properties": {
      "id": {"type": "string", "pattern": "^[a-z0-9-]+$"},
      "name": {"type": "string"},
      "items": {"type": "array", "items": {"$ref": "#/$defs/item"}}
    }
  }}
}"##;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Item {
    id: String,
    name: String,
    items: Vec<Item>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    name: String,
    items: Vec<Item>,
}

fn duplicate(items: &[Item], pointer: &str, seen: &mut HashSet<String>) -> Option<Problem> {
    for (i, item) in items.iter().enumerate() {
        let at = format!("{pointer}/{i}");
        if !seen.insert(item.id.clone()) {
            return Some(Problem {
                line: 0,
                col: 0,
                path: format!("{at}/id"),
                message: "duplicate".to_owned(),
            });
        }
        if let Some(found) = duplicate(&item.items, &format!("{at}/items"), seen) {
            return Some(found);
        }
    }
    None
}

fn schema() -> Schema<File> {
    let rule = Rule::<File> {
        doc: "ids are unique",
        check: Box::new(|file, _| duplicate(&file.items, "/items", &mut HashSet::new())),
    };
    Schema::new(SCHEMA, vec![rule]).unwrap()
}

fn skipping(max: usize) -> Schema<File> {
    let element = Regex::new(r"^(?:/items/\d+)+").unwrap();
    schema().skipping(Skip {
        element: Box::new(move |pointer| element.find(pointer).map(|m| m.as_str().to_owned())),
        stand_in: Box::new(|_, n| json!({"id": format!("skipped-{n}"), "name": "skipped"})),
        max,
    })
}

struct Case {
    name: &'static str,
    source: &'static str,
    max: usize,
    skipped: &'static [(&'static str, i64)],
    /// Part of the whole-file problem and its line, 0 for any.
    whole: Option<(&'static str, i64)>,
}

#[test]
fn drops_bad_items() {
    let cases = [
        Case {
            name: "bad element mid-array",
            max: 10,
            source: "name: f\nitems:\n  - id: a\n    name: A\n  - id: BAD ID\n    name: B\n  - id: c\n    name: C\n",
            skipped: &[("/items/1", 5)],
            whole: None,
        },
        Case {
            name: "nested element only",
            max: 10,
            source: "name: f\nitems:\n  - id: a\n    name: A\n    items:\n      - id: x\n        name: X\n      - id: Y!\n        name: Y\n",
            skipped: &[("/items/0/items/1", 8)],
            whole: None,
        },
        Case {
            name: "parent and child both bad",
            max: 10,
            source: "name: f\nitems:\n  - id: a\n    name: A\n    items:\n      - id: X!\n        name: X\n  - id: B!\n    name: B\n",
            skipped: &[("/items/0/items/0", 6), ("/items/1", 8)],
            whole: None,
        },
        Case {
            name: "duplicate id skips later",
            max: 10,
            source: "name: f\nitems:\n  - id: a\n    name: A\n  - id: a\n    name: B\n",
            skipped: &[("/items/1", 5)],
            whole: None,
        },
        Case {
            name: "max reached",
            max: 2,
            source: "name: f\nitems:\n  - id: A!\n    name: A\n  - id: B!\n    name: B\n  - id: C!\n    name: C\n",
            skipped: &[("/items/0", 3), ("/items/1", 5)],
            whole: Some(("invalid format", 7)),
        },
        Case {
            name: "top-level problem stays whole-file",
            max: 10,
            source: "items:\n  - id: A!\n    name: A\n",
            skipped: &[],
            whole: Some(("name is required", 0)),
        },
        Case {
            name: "yaml syntax",
            max: 10,
            source: "name: f\n  bad: [\n",
            skipped: &[],
            whole: Some(("syntax", 2)),
        },
    ];
    for case in cases {
        let (out, skipped) = skipping(case.max).decode_skipping(case.source.as_bytes());
        let found: Vec<(&str, i64)> = skipped
            .iter()
            .map(|s| (s.pointer.as_str(), s.problem.line))
            .collect();
        assert_eq!(found, case.skipped, "{}", case.name);
        match case.whole {
            None => {
                let file = out.unwrap_or_else(|p| panic!("{}: {p:?}", case.name));
                assert_eq!(file.name, "f", "{}", case.name);
                if case.name == "bad element mid-array" {
                    let ids: Vec<_> = file.items.iter().map(|i| i.id.as_str()).collect();
                    assert_eq!(ids, ["a", "skipped-0", "c"]);
                }
            }
            Some((part, line)) => {
                let problem = out.expect_err(case.name);
                assert!(problem.message.contains(part), "{}: {problem:?}", case.name);
                assert!(
                    line == 0 || problem.line == line,
                    "{}: {problem:?}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn without_skipping_the_first_problem_fails() {
    let problem = schema()
        .decode("f.yaml", b"name: f\nitems:\n  - id: A!\n    name: A\n")
        .unwrap_err();
    assert_eq!((problem.path.as_str(), problem.line), ("/items/0/id", 3));
}
