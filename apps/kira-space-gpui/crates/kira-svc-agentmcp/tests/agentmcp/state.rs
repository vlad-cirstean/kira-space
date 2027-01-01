use kira_svc_agentmcp::space::{MAX_STATUS_CHARS, ROLE_ORCHESTRATOR};
use serde_json::{Value, json};

use crate::support::{Agent, Rig, grant, rig, space_grant};

fn register(rig: &Rig, grant: kira_svc_agentmcp::Grant) -> (Agent, kira_svc_agentmcp::Registered) {
    let held = rig.server.register(grant).unwrap();
    (Agent::read(held.config_path()), held)
}

fn listed(tools: &[Value]) -> String {
    serde_json::to_string(tools).unwrap()
}

#[tokio::test]
async fn a_badly_shaped_call_is_an_invalid_item_with_a_fix() {
    let rig = rig();
    let (agent, _held) = register(&rig, space_grant(|_| {}));
    for args in [
        json!({"action": "operation.cancel", "opId": "op-1"}),
        json!({"action": "operation.cancel", "args": {"opId": "op-1", "color": "red"}}),
        json!({"action": "operation.cancel", "args": {}}),
        json!({"action": "operation.cancel", "args": "{\"opId\": \"op-1\"}"}),
        json!({"action": "operation.cancel", "args": {"opId": 7}}),
    ] {
        let result = agent.call("state", args.clone()).await;
        assert_ne!(result["isError"], true, "{args}");
        let item = &result["structuredContent"]["items"][0];
        assert_eq!(item["status"], "invalid", "{args}");
        assert_ne!(item["fix"].as_str().unwrap_or_default(), "", "{args}");
    }
    assert!(rig.space.calls().is_empty());
}

#[tokio::test]
async fn a_failed_tool_tells_the_agent_nothing_of_the_cause() {
    let rig = rig();
    let (agent, _held) = register(&rig, space_grant(|_| {}));
    let item = agent
        .state("operation.cancel", json!({"opId": "broken"}))
        .await;
    assert_eq!(item["status"], "failed");
    assert!(!item.to_string().contains("disk on fire"), "{item}");
}

/// Bytes/4 of the `tools/list` JSON: each turn of each run pays for it.
#[tokio::test]
async fn each_grant_lists_within_its_token_budget() {
    let rig = rig();
    type Set = fn(&mut kira_svc_agentmcp::Grant);
    let cases: [(&str, Set, usize); 5] = [
        ("run", |g| g.run_id = "r".into(), 368),
        ("session", |g| g.session_id = "s".into(), 368),
        (
            "session-spawn",
            |g| {
                g.session_id = "s".into();
                g.spawn_agents = true;
            },
            421,
        ),
        (
            "orchestrator",
            |g| {
                g.run_id = "r".into();
                g.role = ROLE_ORCHESTRATOR.into();
                g.spawn = true;
            },
            962,
        ),
        (
            "orchestrator-child",
            |g| g.role = ROLE_ORCHESTRATOR.into(),
            605,
        ),
    ];
    for (name, set, budget) in cases {
        let (agent, held) = register(&rig, space_grant(set));
        let tokens = listed(&agent.tools().await).len() / 4;
        assert!(tokens <= budget, "{name}: {tokens} tokens, budget {budget}");
        held.release();
    }
}

#[tokio::test]
async fn create_task_says_it_waits_only_when_it_does() {
    let rig = rig();
    for confirm in [false, true] {
        let grant = space_grant(|g| {
            g.role = ROLE_ORCHESTRATOR.into();
            g.spawn = true;
            g.confirm_create = confirm;
        });
        let (agent, held) = register(&rig, grant);
        let tools = agent.tools().await;
        let create = tools.iter().find(|tool| tool["name"] == "create_task");
        let text = create.unwrap()["description"].as_str().unwrap();
        assert_eq!(text.contains("Ask the user to approve"), confirm, "{text}");
        assert_eq!(text.contains("It is created at once"), !confirm, "{text}");
        held.release();
    }
}

#[tokio::test]
async fn a_run_finishes_with_done_failed_or_needs_input_only() {
    let rig = rig();
    let (agent, _held) = register(&rig, grant(|g| g.run_id = "run-i".into()));
    let tools = agent.tools().await;
    assert_eq!(tools.len(), 1);
    assert_eq!(
        tools[0]["inputSchema"]["properties"]["status"]["enum"],
        json!(["done", "failed", "needs_input"])
    );
}

#[tokio::test]
async fn progress_arrives_in_order_before_the_result() {
    let rig = rig();
    let (agent, _held) = register(&rig, space_grant(|_| {}));
    let params = json!({
        "name": "state",
        "arguments": {"action": "operation.cancel", "args": {"opId": "progress"}},
        "_meta": {"progressToken": "tok"},
    });
    let messages = agent.messages("tools/call", params).await;
    let reported: Vec<(f64, &str)> = messages
        .iter()
        .filter(|message| message["method"] == "notifications/progress")
        .map(|message| {
            let params = &message["params"];
            (
                params["progress"].as_f64().unwrap(),
                params["message"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(reported, [(1.0, "preparing one"), (2.0, "preparing two")]);
    assert!(messages.last().unwrap()["result"].is_object());
}

#[tokio::test]
async fn no_grant_lists_a_proof_tool() {
    let rig = rig();
    for run in ["", "run-1"] {
        let (agent, held) = register(&rig, space_grant(|g| g.run_id = run.into()));
        for name in agent.tool_names().await {
            assert!(!name.contains("proof") && name != "create", "{name}");
        }
        held.release();
    }
}

#[tokio::test]
async fn agent_spawn_is_listed_for_who_may_spawn() {
    let rig = rig();
    type Set = fn(&mut kira_svc_agentmcp::Grant);
    let cases: [(Set, bool); 3] = [
        (|_| {}, false),
        (|g| g.spawn_agents = true, true),
        (|g| g.role = ROLE_ORCHESTRATOR.into(), true),
    ];
    for (set, want) in cases {
        let (agent, held) = register(&rig, space_grant(set));
        assert_eq!(listed(&agent.tools().await).contains("agent.spawn"), want);
        held.release();
    }
}

#[tokio::test]
async fn a_step_session_keeps_the_orchestrators_actions_shut() {
    let rig = rig();
    let (step, _held) = register(&rig, space_grant(|g| g.session_id = "s".into()));
    let lines = listed(&step.tools().await);
    for action in [
        "waiting.set",
        "status.set",
        "step.enter",
        "step.goto",
        "step.decide",
        "workflow.pick",
    ] {
        assert!(!lines.contains(&format!("{action}:")), "{action}");
    }
    for status in ["failed", "skipped"] {
        let item = step.state("step.finish", json!({"status": status})).await;
        assert_ne!(item["status"], "invalid", "{item}");
    }
    let item = step.state("status.set", json!({"text": "review"})).await;
    assert_eq!(item["status"], "invalid");
    assert!(item["message"].as_str().unwrap().contains("message.send"));
    let item = step.state("step.goto", json!({"to": "Plan"})).await;
    assert_eq!(item["status"], "invalid");

    let grant = space_grant(|g| g.role = ROLE_ORCHESTRATOR.into());
    let (lead, _lead_held) = register(&rig, grant);
    let lines = listed(&lead.tools().await);
    assert!(lines.contains("status.set:"));
    assert!(lines.contains(&format!("Max {MAX_STATUS_CHARS} characters")));
}

/// An orchestrator's list has steps and substeps, a step agent's one level of substeps.
#[tokio::test]
async fn a_step_list_is_checked_to_its_depth() {
    let rig = rig();
    let orchestrator = space_grant(|g| g.role = ROLE_ORCHESTRATOR.into());
    let (lead, _lead) = register(&rig, orchestrator);
    let (step, _step) = register(&rig, space_grant(|_| {}));
    let cases = [
        (
            &lead,
            json!([{"name": "Build", "steps": [{"name": "unit", "state": "done"}, {"name": "lint", "state": "skipped", "reason": "none"}]}]),
            "",
        ),
        (
            &step,
            json!([{"name": "unit", "steps": []}]),
            "one level only",
        ),
        (
            &lead,
            json!([{"name": "Build", "steps": [{"name": "unit", "steps": [{"name": "x"}]}]}]),
            "steps[0].steps[0].steps: substeps have one level only",
        ),
        (
            &lead,
            json!([{"name": "Build", "steps": [{"name": "lint", "state": "skipped"}]}]),
            "",
        ),
        (
            &lead,
            json!([{"name": "Build", "state": "failed"}]),
            "state is one of pending, partial, done, skipped",
        ),
        (
            &lead,
            json!([{"name": "A", "steps": [{"name": "A"}]}, {"name": "B"}]),
            "",
        ),
        (
            &lead,
            json!([{"name": "A", "steps": [{"name": "x"}, {"name": "x"}]}]),
            "\"x\" is used twice in steps[0].steps",
        ),
        (&lead, json!([{"name": "A", "item": "x"}]), "no field item"),
        (
            &lead,
            json!([{"name": "A", "goal": "é".repeat(505)}]),
            "steps[0].goal is 505 characters, at most 500: ",
        ),
    ];
    for (agent, steps, refusal) in cases {
        let item = agent.state("steps.set", json!({"steps": steps})).await;
        let message = item["message"].as_str().unwrap();
        let refused = item["status"] == "invalid";
        assert_eq!(refused, !refusal.is_empty(), "{message}");
        assert!(message.contains(refusal), "{message}, want {refusal}");
    }
    // An omitted `steps` differs from an empty one.
    let steps = json!([{"name": "A"}, {"name": "B", "steps": []}]);
    lead.state("steps.set", json!({"steps": steps})).await;
    let sent = rig.space.steps.lock().unwrap().pop().unwrap();
    assert_eq!(sent[0].steps, None);
    assert_eq!(sent[1].steps, Some(Vec::new()));
}
