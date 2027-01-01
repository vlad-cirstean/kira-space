//! Spawn environment and the repaint of a reopened session.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/daemon.rs"]
mod daemon;
#[cfg(test)]
#[path = "common/link.rs"]
mod link;
#[cfg(test)]
#[path = "common/client.rs"]
mod running;

#[cfg(test)]
mod cases {
    use std::sync::Arc;
    use std::time::Duration;

    use futures_util::future::BoxFuture;
    use kira_runner_client::{BoxError, Handler};
    use kira_runner_journal::Kind;
    use kira_runner_proto::message::{MODE_PIPE, MODE_PTY, Record, SpawnSpec};
    use kira_runner_testkit::client::{MemStore, client, hooks, pipe_spec, unix, wait_for};
    use kira_runner_testkit::hooks::body;
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::link::{Fault, FaultyTransport};
    use kira_runner_testkit::scenario::{Hold, LIMIT, finished, peer_options};
    use kira_runner_testkit::seeds;

    use super::common::case;
    use super::running::run;
    use super::{daemon, link};

    const WAIT: Duration = Duration::from_secs(10);

    /// `add_env` joins the daemon's own base environment, or an explicit `env`, and wins over both.
    #[test]
    fn spawn_add_env() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let c = run(client(
                Arc::new(unix(dir.path())),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            for (name, env) in [
                ("base", vec![]),
                ("explicit", vec!["KIRA_BASE=old".to_owned()]),
            ] {
                let id = format!("env-{name}");
                let spec = SpawnSpec {
                    env,
                    add_env: vec!["KIRA_ADD=added".to_owned(), "KIRA_BASE=over".to_owned()],
                    ..pipe_spec(&id, r#"echo "$KIRA_ADD:$KIRA_BASE""#)
                };
                c.start(spec).await.unwrap();
                let ledger = Arc::new(Ledger::default());
                let session = c.open(&id, ledger.clone()).await.unwrap();
                finished(&session, LIMIT).await.unwrap();
                assert!(
                    ledger.saw("added:over"),
                    "{name}: {:?}",
                    ledger.texts(Kind::Line)
                );
            }
            c.close().await;
            daemon.close().await;
        });
    }

    /// Keeps what a reopened session applied apart from what it only repainted. Like the desktop's
    /// backend it paints output and lines, never a hook or an exit.
    #[derive(Default)]
    struct Repainting {
        applied: Ledger,
        painted: Ledger,
    }

    impl Handler for Repainting {
        fn apply<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
            self.applied.apply(record)
        }

        fn repaint<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
            if record.kind == Kind::Output as u8 || record.kind == Kind::Line as u8 {
                return self.painted.apply(record);
            }
            Box::pin(std::future::ready(Ok(())))
        }
    }

    fn text(ledger: &Ledger) -> String {
        let mut text = String::from_utf8_lossy(&ledger.output()).into_owned();
        for line in ledger.texts(Kind::Line) {
            text.push_str(&String::from_utf8_lossy(&line));
            text.push('\n');
        }
        text
    }

    async fn reopen(mode: &str, rng: fastrand::Rng) {
        let dir = tempfile::tempdir().expect("dir");
        let daemon = daemon::start(dir.path(), peer_options()).await;
        let hold = Hold::new(dir.path(), "a3");
        let script = format!("{}; echo a3", hold.after("echo a1; echo a2"));
        let mut spec = pipe_spec("s1", &script);
        if mode == MODE_PTY {
            spec.mode = MODE_PTY.to_owned();
            spec.cols = 80;
            spec.rows = 24;
        }
        let store = Arc::new(MemStore::default());
        let a = run(client(Arc::new(unix(dir.path())), store.clone(), |_| {}));
        a.start(spec).await.unwrap();
        let before = Arc::new(Ledger::default());
        let old = a.open("s1", before.clone()).await.unwrap();
        wait_for(WAIT, "output before the restart", || before.saw("a2"))
            .await
            .unwrap();
        let clean = link::open(dir.path()).await;
        let posts = hooks((*clean).clone()).await.unwrap();
        posts.post("s1", &body("s1", 0)).await.unwrap();
        wait_for(WAIT, "the hook applied", || {
            before.texts(Kind::Hook).len() == 1
        })
        .await
        .unwrap();
        let last = old.last();
        // The old desktop quits; the session keeps running.
        old.close();
        a.close().await;

        let kinds = [Fault::Cut, Fault::Truncate];
        let faulty = FaultyTransport::random(unix(dir.path()), rng, 1, Duration::ZERO, &kinds);
        let b = run(client(Arc::new(faulty.clone()), store, |_| {}));
        let seen = Arc::new(Repainting::default());
        let session = b.open_repaint("s1", seen.clone()).await.unwrap();
        hold.release().unwrap();
        finished(&session, Duration::from_secs(30)).await.unwrap();
        assert!(session.error().is_none(), "{:?}", session.error());

        let painted = seen.painted.entries();
        assert!(
            painted.iter().all(|entry| entry.seq <= last),
            "repainted past {last}"
        );
        assert!(
            painted.windows(2).all(|pair| pair[0].seq < pair[1].seq),
            "repaint out of order"
        );
        // A clean replay holds all of what the old desktop saw.
        if faulty.fired() == 0 {
            let got = text(&seen.painted);
            assert!(
                got.contains("a1") && got.contains("a2"),
                "repainted {got:?}"
            );
        }
        let applied = seen.applied.entries();
        assert_eq!(applied.first().map(|entry| entry.seq), Some(last + 1));
        assert!(
            applied
                .windows(2)
                .all(|pair| pair[1].seq == pair[0].seq + 1),
            "applied hole or repeat"
        );
        assert!(
            applied.iter().all(|entry| entry.kind != Kind::Hook),
            "a hook applied again"
        );
        seen.applied.check(false).unwrap();
        let got = text(&seen.applied);
        assert!(got.contains("a3") && !got.contains("a1"), "applied {got:?}");
        let exits = seen.applied.exits();
        assert!(
            matches!(exits.as_slice(), [exit] if exit.code == 0),
            "{exits:?}"
        );

        drop(posts);
        b.close().await;
        clean.close().await;
        daemon.close().await;
    }

    /// A restarted desktop reopens its session with a repaint: every record applied before goes to
    /// `repaint` in order, never to `apply`, hooks reach neither, and what comes after goes to
    /// `apply` once. A link cut during the replay repeats and loses nothing.
    #[test]
    fn repaint_reopen() {
        case(async {
            for mode in [MODE_PIPE, MODE_PTY] {
                seeds::each("repaint_reopen", 3, async |_, rng| reopen(mode, rng).await)
                    .await
                    .unwrap();
            }
        });
    }
}
