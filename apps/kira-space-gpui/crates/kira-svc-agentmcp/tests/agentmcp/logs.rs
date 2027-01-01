//! No token reaches a log, and no content reaches an event of this crate's.

use std::io;
use std::sync::{Arc, Mutex};

use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

use crate::support::{Agent, grant, rig_with, space_grant};

#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl io::Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Sink {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

const ARGUMENT: &str = "seeded-argument-9f31";
const EXTRA_TOKEN: &str = "seeded-extra-token-77ac";

/// The subscriber is the process's: the service logs from tasks of its own. `rmcp` logs whole
/// messages below `info`, so content is checked in its events from `info` up only.
#[tokio::test]
async fn no_event_holds_a_token_or_content() {
    let sink = Sink::default();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(sink.clone())
        .init();

    let rig = rig_with(|options| {
        options.store = Some(Arc::new(crate::support::MemGrants::default()));
    });
    let mut run = grant(|g| {
        g.run_id = "run-logs".into();
        g.runner_port = 4242;
    });
    run.extra = vec![kira_svc_agents::mcp::McpServer {
        name: "other".into(),
        url: "http://127.0.0.1:1/mcp".into(),
        headers: [("Authorization".into(), format!("Bearer {EXTRA_TOKEN}"))].into(),
        ..Default::default()
    }];
    let stored = rig.server.register(run).unwrap();
    let space = rig
        .server
        .register(space_grant(|g| g.run_id = "run-space".into()))
        .unwrap();
    let mut runner = Agent::read(stored.config_path());
    runner.url = format!("http://127.0.0.1:{}/mcp", rig.server.port().unwrap());
    let agent = Agent::read(space.config_path());

    runner.initialize().await;
    runner
        .call("finish_step", json!({"status": "done", "reason": ARGUMENT}))
        .await;
    runner
        .call("finish_step", json!({"status": ARGUMENT}))
        .await;
    agent.tools().await;
    agent.state("note.add", json!({"text": ARGUMENT})).await;
    agent.state(ARGUMENT, json!({})).await;
    agent
        .state("operation.cancel", json!({"opId": "broken"}))
        .await;
    agent.call(ARGUMENT, json!({})).await;
    agent.post(&[], format!("{{{ARGUMENT}")).await;
    agent.post(&[("origin", "http://x")], "{}".into()).await;
    stored.release();
    runner.post(&[], "{}".into()).await;
    rig.server.close();

    let log = String::from_utf8(sink.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("agentmcp:"), "nothing was captured");
    for secret in [runner.token(), agent.token(), EXTRA_TOKEN] {
        assert!(!log.contains(secret), "a token is in the log");
    }
    for line in log.lines().filter(|line| line.contains(ARGUMENT)) {
        let payload = line.contains(" rmcp") && (line.contains("DEBUG") || line.contains("TRACE"));
        assert!(payload, "content logged: {line}");
    }
}
