//! Tool lists, instructions and replies as the Go server gave them, recorded in `testdata/`.

use std::collections::HashMap;

use kira_svc_agentmcp::Grant;
use kira_svc_agentmcp::space::ROLE_ORCHESTRATOR;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::support::{Agent, grant, rig, space_grant};

#[derive(Deserialize)]
struct Listing {
    tools: Vec<Value>,
    instructions: String,
}

#[derive(Deserialize)]
struct Call {
    grants: Vec<String>,
    tool: String,
    args: Value,
    #[serde(rename = "isError")]
    failed: bool,
    text: Vec<String>,
    #[serde(default)]
    structured: Value,
}

/// The grants the recordings were taken with.
fn recorded(name: &str) -> Grant {
    let orchestrator = |g: &mut Grant| g.role = ROLE_ORCHESTRATOR.into();
    match name {
        "run" => grant(|g| g.run_id = "r".into()),
        "space-run" => space_grant(|g| g.run_id = "r".into()),
        "session" => space_grant(|g| g.session_id = "s".into()),
        "session-spawn" => space_grant(|g| {
            g.session_id = "s".into();
            g.spawn_agents = true;
        }),
        "orchestrator" => space_grant(|g| {
            g.run_id = "r".into();
            orchestrator(g);
            g.spawn = true;
        }),
        "orchestrator-confirm" => space_grant(|g| {
            orchestrator(g);
            g.spawn = true;
            g.confirm_create = true;
        }),
        "orchestrator-child" => space_grant(orchestrator),
        other => panic!("no grant {other}"),
    }
}

/// Expands `⟪c*n⟫`, a run of one character.
fn expand(value: &mut Value) {
    match value {
        Value::String(text) => {
            while let Some(start) = text.find('⟪') {
                let end = start + text[start..].find('⟫').unwrap();
                let (unit, count) = text[start + '⟪'.len_utf8()..end].rsplit_once('*').unwrap();
                let run = unit.repeat(count.parse().unwrap());
                text.replace_range(start..end + '⟫'.len_utf8(), &run);
            }
        }
        Value::Array(list) => list.iter_mut().for_each(expand),
        Value::Object(map) => map.values_mut().for_each(expand),
        _ => {}
    }
}

/// A line of JSON with its keys in one order: Go writes them as declared, this server sorted.
fn canonical(text: &str) -> String {
    let line = |line: &str| match serde_json::from_str::<Value>(line) {
        Ok(value) => kira_base::json::go_text(&value),
        Err(_) => line.to_owned(),
    };
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

#[tokio::test]
async fn each_grant_lists_what_the_go_server_listed() {
    let listings: HashMap<String, Listing> =
        serde_json::from_str(include_str!("../../testdata/tools.json")).unwrap();
    let rig = rig();
    for (name, listing) in listings {
        let held = rig.server.register(recorded(&name)).unwrap();
        let agent = Agent::read(held.config_path());
        let info = agent.initialize().await["result"].clone();
        assert_eq!(
            info["instructions"].as_str().unwrap_or_default(),
            listing.instructions,
            "{name}"
        );
        let by_name = |tools: Vec<Value>| -> Map<String, Value> {
            tools
                .into_iter()
                .map(|tool| (tool["name"].as_str().unwrap().to_owned(), tool))
                .collect()
        };
        assert_eq!(
            by_name(agent.tools().await),
            by_name(listing.tools),
            "{name}"
        );
        held.release();
    }
}

#[tokio::test]
async fn each_call_is_answered_as_the_go_server_answered_it() {
    let calls: Vec<Call> = serde_json::from_str(include_str!("../../testdata/calls.json")).unwrap();
    let rig = rig();
    let mut agents = HashMap::new();
    let mut differing = Vec::new();
    for mut call in calls {
        expand(&mut call.args);
        expand(&mut call.structured);
        let text: Vec<String> = call
            .text
            .into_iter()
            .map(|text| {
                let mut text = Value::String(text);
                expand(&mut text);
                canonical(text.as_str().unwrap())
            })
            .collect();
        for name in &call.grants {
            let (agent, _) = agents.entry(name.clone()).or_insert_with(|| {
                let held = rig.server.register(recorded(name)).unwrap();
                (Agent::read(held.config_path()), held)
            });
            let result = agent.call(&call.tool, call.args.clone()).await;
            let got: Vec<String> = result["content"]
                .as_array()
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter_map(|block| block["text"].as_str())
                        .map(canonical)
                        .collect()
                })
                .unwrap_or_default();
            let structured = result["structuredContent"].clone();
            let failed = result["isError"] == json!(true);
            if failed != call.failed || got != text || structured != call.structured {
                differing.push(format!(
                    "{name} {} {}\n  want {} {text:?}\n  got  {failed} {got:?}",
                    call.tool, call.args, call.failed
                ));
            }
        }
    }
    let total = differing.len();
    differing.truncate(12);
    assert!(total == 0, "{total} differ:\n{}", differing.join("\n"));
}
