//! No log line holds a token, an environment value or a payload.

#[cfg(test)]
mod common;
#[cfg(test)]
mod daemon;
#[cfg(test)]
mod harness;

#[cfg(test)]
mod cases {
    use std::fmt::{Debug, Write as _};
    use std::net::Ipv4Addr;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use kira_base::sync::lock;
    use kira_runner_client::{State, serve_mcp};
    use kira_runner_proto::message::{GitExec, Message, SpawnSpec};
    use kira_runner_testkit::client::{MemStore, client, hooks, pipe_spec, unix, wait_for};
    use kira_runner_testkit::hooks::Hooks;
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::link::{FaultyTransport, Plan};
    use kira_runner_testkit::scenario::{finished, peer_options};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::TcpStream;
    use tracing::field::{Field, Visit};
    use tracing::span::{Attributes, Id};
    use tracing::{Event, Subscriber};
    use tracing_subscriber::Layer;
    use tracing_subscriber::layer::{Context, SubscriberExt as _};

    use super::common::run;
    use super::daemon;
    use super::harness::test;

    const WAIT: Duration = Duration::from_secs(15);
    const ENV_VALUE: &str = "kira-log-env-value-7f3a";
    const MARKER: &str = "kira-log-payload-9c1e";
    const PASSWORD: &str = "kira-log-password-2b8d";
    const BEARER: &str = "kira-log-bearer-6e4f";
    const BAD_TOKEN: &str = "kira-log-refused-token-a05b";

    /// An MCP call with a bearer; returns the status line.
    async fn mcp_call(port: i64) -> String {
        let port = u16::try_from(port).expect("port");
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .expect("proxy");
        let request = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {BEARER}\r\n\
             Content-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        );
        stream.write_all(request.as_bytes()).await.expect("send");
        let mut response = String::new();
        stream.read_to_string(&mut response).await.expect("read");
        response.lines().next().unwrap_or_default().to_owned()
    }

    /// Every event and span of every level, as text.
    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<String>>);

    struct Line<'a>(&'a mut String);

    impl Visit for Line<'_> {
        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            write!(self.0, " {}={value:?}", field.name()).expect("a string takes any write");
        }
    }

    impl<S: Subscriber> Layer<S> for Capture {
        fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
            let mut text = lock(&self.0);
            event.record(&mut Line(&mut text));
            text.push('\n');
        }

        fn on_new_span(&self, span: &Attributes<'_>, _: &Id, _: Context<'_, S>) {
            let mut text = lock(&self.0);
            span.record(&mut Line(&mut text));
            text.push('\n');
        }
    }

    /// The client's log at every level and the runner's log file at debug level, after a
    /// session that carries each secret through spawn, input, a hook, a file write, a lost link,
    /// a refused call, a refused hook, a failed push and an MCP call.
    #[test]
    fn logs_hold_no_secret() {
        let capture = Capture::default();
        // The one test of this binary, so the process-wide subscriber is its own.
        tracing::subscriber::set_global_default(
            tracing_subscriber::registry().with(capture.clone()),
        )
        .expect("the first subscriber");
        test(async || {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let transport = FaultyTransport::new(unix(dir.path()), 0, |_| Plan::default());
            let c = run(client(
                Arc::new(transport.clone()),
                Arc::new(MemStore::default()),
                |config| {
                    // A desktop whose MCP servers do not run, so a proxied call is refused.
                    config.options.on_peer_stream = Some(Arc::new(|first, mut stream, cancel| {
                        Box::pin(async move {
                            if matches!(first, Message::McpDial(_)) {
                                serve_mcp(&cancel, &mut stream, None).await.ok();
                            }
                        })
                    }));
                },
            ));
            let spec = SpawnSpec {
                argv: vec!["cat".to_owned()],
                add_env: vec![format!("KIRA_LOG_SECRET={ENV_VALUE}")],
                ..pipe_spec("s1", "")
            };
            c.start(spec).await.unwrap();
            let ledger = Arc::new(Ledger::default());
            let session = c.open("s1", ledger.clone()).await.unwrap();
            session
                .input(format!("{MARKER}\n").into_bytes())
                .await
                .unwrap();
            wait_for(WAIT, "the echo", || ledger.saw(MARKER))
                .await
                .unwrap();
            let posts = hooks(c.wait().await.unwrap()).await.unwrap();
            let sent = format!(r#"{{"note":"{MARKER}"}}"#);
            posts.post("s1", &sent).await.unwrap();
            let hook_token = c.hook_env("s1").await.unwrap().token;
            let files = c.files(dir.path().to_str().expect("a text path"));
            files
                .write("note.txt", MARKER.as_bytes(), None)
                .await
                .unwrap();
            c.forget("s1").await.expect_err("forget a running session");
            let refused = Hooks::new(posts.socket().to_owned(), |_| {
                Box::pin(async { BAD_TOKEN.to_owned() })
            });
            refused
                .post("s1", &sent)
                .await
                .expect_err("a hook with a wrong token");
            let repo = dir.path().join("repo");
            std::fs::create_dir(&repo).expect("repo");
            let url = format!("http://kira:{PASSWORD}@127.0.0.1:1/repo.git");
            let runs: [&[&str]; 3] = [
                &["init", "-q"],
                &["commit", "-q", "--allow-empty", "-m", "one"],
                &["push", &url, "HEAD"],
            ];
            let conn = c.wait().await.unwrap();
            let mut exits = Vec::new();
            for args in runs {
                let run = GitExec {
                    dir: repo.to_str().expect("a text path").to_owned(),
                    args: args.iter().map(|&arg| arg.to_owned()).collect(),
                    env: ["AUTHOR", "COMMITTER"]
                        .iter()
                        .flat_map(|who| {
                            [format!("GIT_{who}_NAME=t"), format!("GIT_{who}_EMAIL=t@t")]
                        })
                        .collect(),
                    ..GitExec::default()
                };
                exits.push(conn.git_exec(run).await.expect("git ran").code);
            }
            assert!(
                matches!(exits.as_slice(), [0, 0, code] if *code != 0),
                "{exits:?}"
            );
            let port = conn.mcp_env().await.expect("mcp env").agent;
            let status = mcp_call(port).await;
            assert!(status.contains("503"), "{status}");

            let dials = transport.dials();
            transport.cut_last();
            wait_for(WAIT, "the redial", || {
                transport.dials() > dials && c.state().0 == State::Connected
            })
            .await
            .unwrap();
            session.close_input().await.unwrap();
            finished(&session, WAIT).await.unwrap();
            drop(posts);
            c.close().await;
            daemon.close().await;

            let client_log = lock(&capture.0).clone();
            let runner_log = std::fs::read_to_string(dir.path().join("runner.log")).unwrap();
            // Both captures work: each holds lines this run must produce.
            assert!(
                client_log.contains("message=state"),
                "no client log captured"
            );
            assert!(
                runner_log.contains("hook received"),
                "no debug line captured"
            );
            let secrets = [
                ("the hook token", hook_token.as_str()),
                ("the environment value", ENV_VALUE),
                ("the payload marker", MARKER),
                ("the repository password", PASSWORD),
                ("the MCP bearer", BEARER),
                ("the refused hook's token", BAD_TOKEN),
            ];
            for (name, secret) in secrets {
                assert!(!secret.is_empty(), "{name} is empty");
                // The message names the secret and never prints it.
                assert!(!client_log.contains(secret), "the client log holds {name}");
                assert!(!runner_log.contains(secret), "the runner log holds {name}");
            }
        });
    }
}
