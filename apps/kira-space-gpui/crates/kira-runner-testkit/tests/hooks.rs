//! The hook endpoint over a real socket, with the session manager behind it.

#[cfg(test)]
#[expect(dead_code, reason = "the session tests use the rest of the bed")]
#[path = "sessions/bed.rs"]
mod bed;

#[cfg(test)]
mod relay {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use bytes::Bytes;
    use http_body_util::{BodyExt as _, Full};
    use hyper::header::{AUTHORIZATION, CONNECTION, HOST};
    use hyper::{Request, StatusCode};
    use hyper_util::rt::TokioIo;
    use kira_runner_daemon::hooks::Hooks;
    use kira_runner_daemon::runtime::Spawner;
    use kira_runner_daemon::session::Session;
    use kira_runner_journal::Kind;
    use kira_runner_proto::message::{MODE_PIPE, Record};
    use kira_runner_proto::payload::{self, HookPayload, MAX_HOOK_BODY};
    use serde_json::{Value, json};
    use tempfile::TempDir;
    use tokio::net::{UnixListener, UnixStream};
    use tokio::runtime::Handle;
    use tokio::task::JoinHandle;
    use tokio_util::sync::CancellationToken;

    use crate::bed::{Bed, attach, is, replay, sh, until, within};

    const STOP: &str = r#"{"hook_event_name":"Stop"}"#;

    struct Rig {
        bed: Bed,
        hooks: Arc<Hooks>,
        socket: PathBuf,
        stop: CancellationToken,
        serving: JoinHandle<()>,
        _dir: TempDir,
    }

    impl Rig {
        fn new(decision_timeout: Duration) -> Self {
            let dir = tempfile::tempdir().expect("temp dir");
            let bed = Bed::new(&dir.path().join("state"), |_| {});
            let sink = Arc::new(bed.manager.clone());
            let appends = Spawner::new(Handle::current());
            let hooks = Arc::new(Hooks::new(sink, decision_timeout, appends).expect("hooks"));
            let socket = dir.path().join("hooks.sock");
            let listener = UnixListener::bind(&socket).expect("bind");
            let stop = CancellationToken::new();
            let serving = tokio::spawn(Arc::clone(&hooks).serve(listener, stop.clone()));
            Self {
                bed,
                hooks,
                socket,
                stop,
                serving,
                _dir: dir,
            }
        }

        async fn sleeper(&self, id: &str) -> Arc<Session> {
            self.bed.start(sh(id, MODE_PIPE, "sleep 30")).await
        }

        /// One post with `token` under `terminal`: the status and the answer.
        async fn post(
            &self,
            token: &str,
            terminal: &str,
            wait: Option<u64>,
            body: impl Into<Bytes>,
        ) -> (StatusCode, String) {
            let mut request = Request::post("/hook")
                .header(HOST, "runner")
                .header(CONNECTION, "close")
                .header(AUTHORIZATION, format!("Bearer {token}"))
                .header("x-kira-terminal", terminal);
            if let Some(seconds) = wait {
                request = request.header("x-kira-hook-timeout", seconds);
            }
            let request = request.body(Full::new(body.into())).expect("request");
            within(async {
                let stream = UnixStream::connect(&self.socket).await.expect("connect");
                let (mut sender, connection) =
                    hyper::client::conn::http1::handshake(TokioIo::new(stream))
                        .await
                        .expect("handshake");
                let answer = async move {
                    let response = sender.send_request(request).await.expect("answer");
                    let status = response.status();
                    // A refused body may be cut off before the answer is read whole.
                    let body = response.into_body().collect().await;
                    let body = body.map(|body| body.to_bytes()).unwrap_or_default();
                    (status, String::from_utf8_lossy(&body).into_owned())
                };
                let (answer, _ended) = tokio::join!(answer, connection);
                answer
            })
            .await
        }

        /// The bearer a child of `terminal` gets, used as its own.
        async fn own(&self, terminal: &str, body: &str) -> (StatusCode, String) {
            let token = self.hooks.token_for(terminal);
            self.post(&token, terminal, None, body.to_owned()).await
        }

        async fn close(self) {
            self.stop.cancel();
            within(self.serving).await.expect("the endpoint");
            self.bed.close().await;
        }
    }

    fn hook_bodies(records: &[Record]) -> Vec<Vec<u8>> {
        records
            .iter()
            .filter(|record| is(record, Kind::Hook))
            .map(|record| {
                payload::decode::<HookPayload>(&record.payload)
                    .expect("hook payload")
                    .body
            })
            .collect()
    }

    /// The journaled hooks of a session, which this ends.
    async fn journaled(session: &Arc<Session>) -> Vec<Vec<u8>> {
        session.kill().expect("kill");
        hook_bodies(&replay(session, 1).await)
    }

    fn open_answer(answer: &(StatusCode, String)) -> bool {
        answer.0 == StatusCode::OK && answer.1.trim() == "{}"
    }

    /// A token authenticates its own terminal only: under another terminal's id it is refused and
    /// never reaches that session's journal.
    #[tokio::test(flavor = "multi_thread")]
    async fn hook_token_is_per_terminal() {
        let rig = Rig::new(Duration::from_millis(100));
        let victim = rig.sleeper("victim").await;
        rig.sleeper("attacker").await;
        let forged = r#"{"hook_event_name":"Notification","message":"forged"}"#;
        let before = victim.last_seq();

        let stolen = rig.hooks.token_for("attacker");
        let (status, _) = rig.post(&stolen, "victim", None, forged).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(victim.last_seq(), before, "a refused hook was journaled");
        assert_eq!(rig.own("victim", forged).await.0, StatusCode::OK);

        rig.close().await;
    }

    /// A stop with no desktop to answer goes on at its timeout.
    #[tokio::test(flavor = "multi_thread")]
    async fn hook_relay_stop_fails_open() {
        let rig = Rig::new(Duration::from_millis(100));
        rig.sleeper("t1").await;

        let answer = rig.own("t1", STOP).await;
        assert!(open_answer(&answer), "{answer:?}");

        rig.close().await;
    }

    /// With no desktop: a status hook is on disk and answered at once; a decision hook is on disk,
    /// answered `{}` at its timeout, and a late reply is dropped.
    #[tokio::test(flavor = "multi_thread")]
    async fn hook_relay_offline() {
        let rig = Rig::new(Duration::from_millis(150));
        let session = rig.sleeper("t1").await;

        let (status, _) = rig.post("wrong", "t1", None, "{}").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(rig.own("nope", STOP).await.0, StatusCode::NOT_FOUND);
        let seen = r#"{"hook_event_name":"PostToolUse","tool_name":"Bash"}"#;
        assert_eq!(rig.own("t1", seen).await.0, StatusCode::OK);
        assert_ne!(session.last_seq(), 0, "answered before it was journaled");

        let started = Instant::now();
        let answer = rig.own("t1", STOP).await;
        assert!(open_answer(&answer), "{answer:?}");
        assert!(started.elapsed() >= Duration::from_millis(100));
        rig.hooks
            .reply("t1", session.last_seq(), br#"{"late":true}"#.to_vec());

        let bodies = journaled(&session).await;
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[0], seen.as_bytes());
        rig.close().await;
    }

    /// A decision hook waits for the desktop's reply, sent once it saw the record, and answers
    /// with the reply's body.
    #[tokio::test(flavor = "multi_thread")]
    async fn hook_relay_decision() {
        let rig = Rig::new(Duration::from_secs(20));
        let session = rig.sleeper("t2").await;
        let run = attach(&session, 1);

        let desktop = async {
            let hook = || {
                run.records()
                    .into_iter()
                    .find(|record| is(record, Kind::Hook))
            };
            until(|| hook().is_some()).await;
            let seq = hook().expect("the record").seq;
            rig.hooks.reply("t2", seq, br#"{"allow":true}"#.to_vec());
        };
        let (answer, ()) = tokio::join!(rig.own("t2", STOP), desktop);

        assert_eq!(answer, (StatusCode::OK, r#"{"allow":true}"#.to_owned()));
        run.stop.cancel();
        drop(run.finish().await);
        rig.close().await;
    }

    /// A permission request waits like any decision hook; with no desktop it gets `{}`, so the
    /// agent's own permission flow decides.
    #[tokio::test(flavor = "multi_thread")]
    async fn hook_relay_permission_request() {
        let rig = Rig::new(Duration::from_secs(60));
        let session = rig.sleeper("t4").await;
        let token = rig.hooks.token_for("t4");
        let body = r#"{"hook_event_name":"PermissionRequest","tool_name":"Bash"}"#;

        let started = Instant::now();
        let answer = rig.post(&token, "t4", Some(1), body).await;
        assert!(open_answer(&answer), "{answer:?}");
        let waited = started.elapsed();
        assert!((1..5).contains(&waited.as_secs()), "waited {waited:?}");

        assert_eq!(journaled(&session).await.len(), 1);
        rig.close().await;
    }

    /// A body over the journal's limit and inside the endpoint's is cut to what the desktop
    /// reads; a decision that stays too large goes on, and is not journaled.
    #[tokio::test(flavor = "multi_thread")]
    async fn hook_relay_oversize() {
        let rig = Rig::new(Duration::from_millis(100));
        let session = rig.sleeper("t3").await;
        let pad = "x".repeat(MAX_HOOK_BODY);

        let big = json!({
            "hook_event_name": "PostToolUse",
            "session_id": "abc",
            "tool_name": "Read",
            "tool_response": pad,
            "background_tasks": [{"id": "b1", "status": "running", "command": &pad[..1000]}],
        });
        assert_eq!(rig.own("t3", &big.to_string()).await.0, StatusCode::OK);
        let huge = json!({"hook_event_name": "Stop", "tool_input": pad});
        let answer = rig.own("t3", &huge.to_string()).await;
        assert!(open_answer(&answer), "{answer:?}");
        let over = "x".repeat((4 << 20) + 1);
        assert_eq!(rig.own("t3", &over).await.0, StatusCode::PAYLOAD_TOO_LARGE);

        let bodies = journaled(&session).await;
        assert_eq!(bodies.len(), 1);
        let kept: Value = serde_json::from_slice(&bodies[0]).expect("json");
        assert_eq!(kept.get("tool_response"), None);
        assert_eq!(kept["tool_name"], "Read");
        assert_eq!(kept["kira_slimmed"], true);
        assert_eq!(
            kept["background_tasks"],
            json!([{"id": "b1", "status": "running", "type": null}])
        );
        rig.close().await;
    }
}
