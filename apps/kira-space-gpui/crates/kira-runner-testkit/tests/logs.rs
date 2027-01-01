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
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use kira_base::sync::lock;
    use kira_runner_client::State;
    use kira_runner_proto::message::SpawnSpec;
    use kira_runner_testkit::client::{MemStore, client, hooks, pipe_spec, unix, wait_for};
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::link::{FaultyTransport, Plan};
    use kira_runner_testkit::scenario::{finished, peer_options};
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
    /// session that carries each secret through spawn, input, a hook, a file write, a lost link
    /// and a refused call.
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
                |_| {},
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
