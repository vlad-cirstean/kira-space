use std::os::unix::fs::PermissionsExt as _;
use std::sync::{Arc, Mutex};

use hyper::StatusCode;
use kira_svc_agentmcp::space::ROLE_ORCHESTRATOR;
use kira_svc_agentmcp::{Grant, GrantStore as _, Persisted, ToolCall};
use serde_json::{Value, json};

use crate::support::{
    Agent, MemGrants, Rig, files, grant, options, rig, rig_with, space_grant, start, until,
};

fn run_grant(run: &str) -> Grant {
    grant(|grant| grant.run_id = run.into())
}

#[tokio::test]
async fn finish_step_reports_each_run_to_its_own_grant() {
    let rig = rig();
    let a = rig.server.register(run_grant("run-a")).unwrap();
    let b = rig.server.register(run_grant("run-b")).unwrap();

    let mode = std::fs::metadata(a.config_path()).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    let folder = std::fs::metadata(rig.dir.path().join("mcp")).unwrap();
    assert_eq!(folder.permissions().mode() & 0o777, 0o700);
    let raw = std::fs::read_to_string(a.config_path()).unwrap();
    assert!(raw.contains(r#""timeout":2100000"#), "{raw}");

    let first = Agent::read(a.config_path());
    let second = Agent::read(b.config_path());
    let mut wrong = first.clone();
    wrong.authorization = "Bearer not-a-valid-token".into();
    let (status, _) = wrong.post(&[], "{}".into()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let refused = first
        .call("finish_step", json!({"status": "bogus", "reason": "r"}))
        .await;
    assert_eq!(refused["isError"], true);
    let done = first
        .call("finish_step", json!({"status": "done", "reason": "r"}))
        .await;
    assert_ne!(done["isError"], true, "{done}");
    second
        .call("finish_step", json!({"status": "failed", "reason": "r"}))
        .await;
    assert_eq!(
        *rig.finished.lock().unwrap(),
        ["run-a|done", "run-b|failed"]
    );

    let released = a.config_path().to_owned();
    a.release();
    assert!(!released.exists());
    let (status, _) = first.post(&[], "{}".into()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(second.tool_names().await, ["finish_step"]);
}

#[tokio::test]
async fn only_a_loopback_client_with_a_token_reaches_the_protocol() {
    let rig = rig();
    let held = rig.server.register(run_grant("r")).unwrap();
    let agent = Agent::read(held.config_path());

    let (status, _) = agent
        .post(&[("origin", "http://127.0.0.1")], "{}".into())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = agent.post(&[("host", "evil.example")], "{}".into()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let mut elsewhere = agent.clone();
    elsewhere.url = agent.url.replace("/mcp", "/other");
    let (status, _) = elsewhere.post(&[], "{}".into()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = agent.post(&[], "x".repeat((8 << 20) + 1)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn a_grant_lists_and_calls_its_own_tools_only() {
    let rig = rig();
    let run = rig
        .server
        .register(grant(|g| {
            g.run_id = "run-1".into();
            g.task_id = "task-1".into();
        }))
        .unwrap();
    let space = rig
        .server
        .register(space_grant(|g| g.task_id = "task-1".into()))
        .unwrap();
    let both = rig
        .server
        .register(space_grant(|g| g.run_id = "run-2".into()))
        .unwrap();
    let run = Agent::read(run.config_path());
    let sp = Agent::read(space.config_path());
    let both = Agent::read(both.config_path());

    assert_eq!(run.tool_names().await, ["finish_step"]);
    let refused = run
        .call("state", json!({"action": "operation.cancel"}))
        .await;
    assert_eq!(refused, Value::Null);
    assert_eq!(sp.tool_names().await, ["state"]);
    let refused = sp.call("finish_step", json!({"status": "done"})).await;
    assert_eq!(refused, Value::Null);
    assert!(rig.finished.lock().unwrap().is_empty());
    assert_eq!(both.tool_names().await, ["state"]);

    for (action, fix) in [
        ("branch.switch", "Bash"),
        ("worktree.add", "Bash"),
        ("worktree.remove", "Bash"),
        ("waiting.set", "status.set {text}"),
    ] {
        let item = both.state(action, json!({"branch": "feat/x"})).await;
        assert_eq!(item["status"], "invalid", "{action}");
        assert!(item["fix"].as_str().unwrap().contains(fix), "{item}");
    }
    let item = sp.state("operation.cancel", json!({"opId": "op-1"})).await;
    assert_eq!(item["status"], "done");
    assert_eq!(rig.space.calls(), ["cancel|task-1|op-1"]);

    space.release();
    let (status, _) = sp.post(&[], "{}".into()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_grant_that_allows_nothing_is_refused() {
    let rig = rig();
    let refused = [
        grant(|_| {}),
        grant(|g| g.space = true),
        grant(|g| {
            g.run_id = "r".into();
            g.space = true;
        }),
        grant(|g| {
            g.run_id = "r".into();
            g.spawn = true;
        }),
        grant(|g| {
            g.run_id = "r".into();
            g.runner_port = 4242;
        }),
    ];
    for grant in refused {
        assert!(rig.server.register(grant).is_err());
    }
    assert!(files(&rig.dir).is_empty());
    let bare = rig_with(|options| options.space = None);
    assert!(bare.server.register(space_grant(|_| {})).is_err());
}

#[tokio::test]
async fn a_release_ends_its_own_waiting_call_only() {
    let rig = rig();
    let first = rig.server.register(space_grant(|_| {})).unwrap();
    let second = rig.server.register(space_grant(|_| {})).unwrap();
    let waiting = |held: &kira_svc_agentmcp::Registered| {
        let agent = Agent::read(held.config_path());
        tokio::spawn(async move {
            let args = json!({"action": "operation.cancel", "args": {"opId": "block"}});
            agent.call("state", args).await
        })
    };
    let blocked = waiting(&first);
    let other = waiting(&second);
    until(|| rig.space.calls().len() == 2).await;

    first.release();
    let result = blocked.await.unwrap();
    assert_eq!(result["isError"], true, "{result}");
    assert!(!other.is_finished());

    rig.server.close();
    // The close cuts the other call: an error result or a dropped connection.
    let ended = tokio::time::timeout(std::time::Duration::from_secs(10), other).await;
    assert!(ended.is_ok());
}

#[tokio::test]
async fn every_call_and_its_verdict_are_reported() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let rig = rig_with(move |options| {
        options.on_call = Some(Box::new(move |call: ToolCall| {
            let sink = Arc::clone(&sink);
            Box::new(move |failed, _text| {
                sink.lock().unwrap().push((call.tool, call.run_id, failed));
            })
        }));
    });
    let held = rig
        .server
        .register(grant(|g| {
            g.run_id = "run-1".into();
            g.task_id = "task-1".into();
        }))
        .unwrap();
    let agent = Agent::read(held.config_path());
    agent.call("finish_step", json!({"status": "done"})).await;
    assert_eq!(
        *seen.lock().unwrap(),
        [("finish_step".to_owned(), "run-1".to_owned(), false)]
    );
}

#[tokio::test]
async fn a_stored_grant_outlives_its_server() {
    let store = Arc::new(MemGrants::default());
    let with_store = |rig_options: &mut kira_svc_agentmcp::Options| {
        rig_options.store = Some(store.clone());
    };
    let first = rig_with(with_store);
    let runner = grant(|g| {
        g.run_id = "run-1".into();
        g.session_id = "sess-1".into();
        g.runner_port = 4242;
    });
    let held = first.server.register(runner).unwrap();
    let mut agent = Agent::read(held.config_path());
    assert_eq!(agent.url, "http://127.0.0.1:4242/mcp");
    assert_eq!(store.rows.lock().unwrap().len(), 1);
    let config = held.config_path().to_owned();
    first.server.close();

    // A crash left one config no stored grant owns.
    let stray = config.with_file_name("gone-9.mcp.json");
    std::fs::write(&stray, "{}").unwrap();
    let mut again = options(first.dir.path());
    again.store = Some(store.clone());
    let second = start(again);
    assert!(config.exists() && !stray.exists());

    let restored = second.restore("sess-1").unwrap();
    let runs: Vec<&str> = restored.grants().map(|g| g.run_id.as_str()).collect();
    assert_eq!(runs, ["run-1"]);
    agent.url = format!("http://127.0.0.1:{}/mcp", second.port().unwrap());
    assert_eq!(agent.tool_names().await, ["finish_step"]);

    restored.release();
    assert!(store.rows.lock().unwrap().is_empty());
    let (status, _) = agent.post(&[], "{}".into()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_gone_provider_fails_the_whole_restore() {
    let store = Arc::new(MemGrants::default());
    let rig = rig_with(|options| options.store = Some(store.clone()));
    let runner = grant(|g| {
        g.run_id = "run-1".into();
        g.runner_port = 4242;
    });
    let held = rig.server.register(runner).unwrap();
    let mut agent = Agent::read(held.config_path());
    agent.url = format!("http://127.0.0.1:{}/mcp", rig.server.port().unwrap());
    let mut row = store.rows.lock().unwrap()[0].clone();
    held.release();
    store.put(row.clone()).unwrap();
    row.stored.hash = vec![0; 32];
    row.grant = br#"{"RunID":"run-1","Agent":"gone","RunnerPort":4242}"#.to_vec();
    store.put(row).unwrap();

    let refused = rig.server.restore("run-1").err().unwrap().to_string();
    assert!(refused.contains("provider gone is gone"), "{refused}");
    let (status, _) = agent.post(&[], "{}".into()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(store.rows.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_release_during_a_restore_keeps_the_other_grants() {
    let store = Arc::new(MemGrants::default());
    let rig: Rig = rig_with(|options| options.store = Some(store.clone()));
    let runner = |run: &str| {
        grant(|g| {
            g.run_id = run.into();
            g.session_id = run.into();
            g.runner_port = 4242;
        })
    };
    let live = rig.server.register(runner("live")).unwrap();
    let kept = rig.server.register(runner("kept")).unwrap();
    let agent = Agent::read(kept.config_path());
    let restored = std::thread::scope(|scope| {
        let restoring = scope.spawn(|| rig.server.restore("kept"));
        live.release();
        restoring.join().unwrap()
    })
    .unwrap();
    assert_eq!(restored.grants().count(), 1);
    assert_eq!(store.rows.lock().unwrap().len(), 1);
    let mut agent_at = agent.clone();
    agent_at.url = format!("http://127.0.0.1:{}/mcp", rig.server.port().unwrap());
    assert_eq!(agent_at.tool_names().await, ["finish_step"]);
}

/// The stored form is the Go app's, both ways; a grant stored without `ConfirmCreate` reads as
/// confirmation off.
#[tokio::test]
async fn the_stored_grant_is_in_the_go_shape() {
    let store = Arc::new(MemGrants::default());
    let rig = rig_with(|options| options.store = Some(store.clone()));
    let full = space_grant(|g| {
        g.session_id = "s".into();
        g.role = ROLE_ORCHESTRATOR.into();
        g.spawn = true;
        g.confirm_create = true;
        g.runner_port = 7;
    });
    let held = rig.server.register(full).unwrap();
    let row = store.rows.lock().unwrap()[0].clone();
    assert_eq!(
        String::from_utf8(row.grant.clone()).unwrap(),
        r#"{"RunID":"","TaskID":"t","SessionID":"s","Space":true,"Role":"orchestrator","Spawn":true,"ConfirmCreate":true,"StepID":"","Agent":"claude","RunnerPort":7}"#
    );

    let mut agent = Agent::read(held.config_path());
    held.release();
    store
        .put(Persisted {
            grant: br#"{"TaskID":"t","Space":true,"Role":"orchestrator","Spawn":true,"Agent":"claude"}"#
                .to_vec(),
            ..row
        })
        .unwrap();
    let _restored = rig.server.restore("s").unwrap();
    agent.url = format!("http://127.0.0.1:{}/mcp", rig.server.port().unwrap());
    let tools = agent.tools().await;
    let create = tools.iter().find(|tool| tool["name"] == "create_task");
    let text = create.unwrap()["description"].as_str().unwrap();
    assert!(text.contains("It is created at once"), "{text}");
}

#[tokio::test]
async fn an_extra_server_needs_a_name_of_its_own() {
    use kira_svc_agents::mcp::McpServer;
    let rig = rig();
    for name in ["", "kira-space"] {
        let mut grant = run_grant("r");
        grant.extra = vec![McpServer {
            name: name.into(),
            ..McpServer::default()
        }];
        assert!(rig.server.register(grant).is_err(), "{name:?}");
    }
}
