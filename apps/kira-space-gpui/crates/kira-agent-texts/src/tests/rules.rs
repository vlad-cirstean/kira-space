//! What every entry must hold, and that each agent rule is stated once.

use std::collections::HashSet;

use kira_wire::llmprompts::Kind;
use serde_json::Value as Json;

use crate::template::direct_includes;
use crate::{entries, entry};

/// Each agent-facing rule reads as its phrase in one fragment only; others include the fragment.
const ONE_SOURCE: &[(&str, &[&str])] = &[
    ("space.rule.gitLocal", &["any git or gh command"]),
    (
        "space.rule.gitBookkeeping",
        &["Kira follows branch switches"],
    ),
    ("space.rule.gitNetwork", &["outside any sandbox"]),
    ("space.rule.worktrees", &["Task worktree folder:"]),
    ("space.rule.otherAgents", &["grants no permission"]),
    (
        "space.rule.finish",
        &["handover draft, then", "state step.finish once"],
    ),
    (
        "space.rule.folder",
        &[
            "README.md there has the format",
            "check state.yaml fileErrors",
        ],
    ),
    ("space.rule.links", &["links.yaml"]),
    ("space.rule.playbooks", &["(state workflow.pick)"]),
    ("space.rule.stopAgain", &["Stopping again ends this turn"]),
];

#[test]
fn each_rule_has_one_source() {
    for (fragment, phrases) in ONE_SOURCE {
        for phrase in *phrases {
            let source = entry(fragment).unwrap();
            assert!(
                source.default.contains(phrase),
                "{fragment} no longer says {phrase:?}: update the phrase list"
            );
            let restated: Vec<&str> = entries()
                .iter()
                .filter(|e| e.id != *fragment && e.default.contains(phrase))
                .map(|e| e.id)
                .collect();
            assert!(
                restated.is_empty(),
                "{restated:?} restate {phrase:?}: include {fragment} instead"
            );
        }
    }
}

#[test]
fn every_entry_is_consistent() {
    let catalog: Json = serde_json::from_str(include_str!(
        "../../../../../../packages/theme/src/i18n/en.json"
    ))
    .unwrap();
    let mut seen = HashSet::new();
    for e in entries() {
        assert!(seen.insert(e.id), "{}: duplicate id", e.id);
        assert!(!e.apps.is_empty() && !e.default.is_empty(), "{}", e.id);
        let keyed = e.kind != Kind::TOOL && e.kind != Kind::ARGUMENT;
        for key in [&e.title_key, &e.purpose_key, &e.used_by_key] {
            assert_eq!(!key.is_empty(), keyed, "{}: catalog keys", e.id);
            if keyed {
                let pointer = format!("/{}", key.replace('.', "/"));
                assert!(catalog.pointer(&pointer).is_some(), "{}: no {key}", e.id);
            }
        }
        assert!(keyed || !e.name.is_empty(), "{}: no name", e.id);
        if e.kind == Kind::ARGUMENT {
            let parent = entry(e.parent).unwrap();
            assert!(
                parent.kind == Kind::TOOL && parent.apps == e.apps && parent.applies == e.applies,
                "{}: parent",
                e.id
            );
            assert_eq!(e.id, format!("{}.arg.{}", e.parent, e.field));
        } else {
            assert!(e.parent.is_empty() && e.field.is_empty(), "{}", e.id);
        }
        let included = direct_includes(e.default);
        for fragment in e.required_fragments {
            assert!(
                included.iter().any(|i| i == fragment),
                "{}: default does not include {fragment}",
                e.id
            );
        }
    }
}
