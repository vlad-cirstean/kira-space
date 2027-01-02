//! Against a real engine: status, lists, actions, logs, a shell, stats and a closing window.
//! Skipped without one, failed with `KIRA_FLOW_DOCKER=require`.

#[cfg(test)]
mod cases {
    use std::sync::Arc;
    use std::time::Duration;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use hyper::Method;
    use kira_backend::message::Events;
    use kira_service::Ctx;
    use kira_svc_docker::engine::{Client, Engine, Env};
    use kira_svc_docker::exec::Execs;
    use kira_svc_docker::logs::Logs;
    use kira_svc_docker::stats::Hub;
    use kira_svc_docker::{actions, resources};
    use kira_wire::docker::{ExecOpenArgs, LogsOpenArgs};
    use serde_json::{Value, json};

    /// A `mirror.gcr.io` name, as Docker Hub is blocked in the sandbox.
    const IMAGE: &str = "mirror.gcr.io/library/alpine:3.20";
    const NAME: &str = "kira-svc-docker-real";

    async fn connected(engine: &Engine) -> Option<Arc<Client>> {
        let client = engine.client().await.ok()?;
        client.get("/_ping").await.ok()?;
        let path = format!("/images/create?fromImage={IMAGE}");
        client.raw(Method::POST, &path, None).await.ok()?;
        Some(client)
    }

    async fn state(client: &Client, id: &str) -> String {
        let rows = resources::containers(client, true).await.unwrap();
        let row = rows.into_iter().find(|row| row.id == id);
        row.map(|row| row.state).unwrap_or_default()
    }

    async fn settles(client: &Client, id: &str, want: &str) {
        for _ in 0..150 {
            if state(client, id).await == want {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("state is not {want}");
    }

    async fn event(events: &Events, channel: &str, wanted: impl Fn(&Value) -> bool) {
        let found = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let event = events.recv().await.unwrap();
                if event.channel == channel && wanted(&json!(event.payload)) {
                    return;
                }
            }
        });
        found.await.unwrap_or_else(|_| panic!("no {channel} event"));
    }

    async fn streams(ctx: &Ctx, engine: &Arc<Engine>, events: &Events, id: &str) {
        let logs = Logs::new(ctx.clone(), engine.clone());
        let open = LogsOpenArgs {
            window_key: "w1".to_owned(),
            stream_id: "s1".to_owned(),
            container_id: id.to_owned(),
            tail: 0,
            follow: true,
            timestamps: false,
        };
        logs.open(open).await.unwrap();
        event(events, "kira:docker:logs", |got| {
            got["lines"]
                .as_array()
                .is_some_and(|l| l.iter().any(|l| l["text"] == "tick"))
        })
        .await;

        let execs = Execs::new(ctx.clone(), engine.clone());
        let shell = ExecOpenArgs {
            window_key: "w1".to_owned(),
            terminal_id: "t1".to_owned(),
            container_id: id.to_owned(),
            cols: 80,
            rows: 24,
        };
        execs.open(shell).await.unwrap();
        execs
            .write("t1", &STANDARD.encode("exit 7\n"))
            .await
            .unwrap();
        event(events, "kira:docker:exec", |got| got["exitCode"] == 7).await;

        let stats = Hub::new(ctx.clone(), engine.clone());
        stats.subscribe("w1", vec![id.to_owned()]);
        event(events, "kira:docker:stats", |got| {
            got["samples"][0]["memLimit"]
                .as_u64()
                .is_some_and(|limit| limit > 0)
        })
        .await;

        stats.unsubscribe("w1");
        logs.close_window("w1");
        execs.close_window("w1");
    }

    #[test]
    fn a_real_engine_lists_acts_and_streams() {
        let (backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
        let events = backend.events();
        let engine = Arc::new(Engine::new(ctx.clone(), Env::host()));
        let inner = ctx.clone();
        kira_service::testkit::wait(&ctx, async move {
            let Some(client) = connected(&engine).await else {
                let required = std::env::var("KIRA_FLOW_DOCKER").is_ok_and(|v| v == "require");
                assert!(!required, "no docker engine");
                return;
            };
            let status = engine.status(true).await;
            assert_eq!(status.state, "ok", "{status:?}");
            assert!(!status.engine.unwrap().version.is_empty());

            let remove = format!("/containers/{NAME}?force=1");
            client.raw(Method::DELETE, &remove, None).await.ok();
            let script = "trap 'exit 0' TERM; while true; do echo tick; sleep 1; done";
            let body = json!({"Image": IMAGE, "Cmd": ["sh", "-c", script]});
            let path = format!("/containers/create?name={NAME}");
            let made = client.raw(Method::POST, &path, Some(&body)).await.unwrap();
            let made: Value = serde_json::from_slice(&made).unwrap();
            let id = made["Id"].as_str().unwrap().to_owned();

            actions::start(&client, &id).await.unwrap();
            settles(&client, &id, "running").await;
            actions::stop(&client, &id).await.unwrap();
            settles(&client, &id, "exited").await;
            actions::start(&client, &id).await.unwrap();
            settles(&client, &id, "running").await;
            streams(&inner, &engine, &events, &id).await;
            client.raw(Method::DELETE, &remove, None).await.unwrap();
        })
        .unwrap();
    }
}
