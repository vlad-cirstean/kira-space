//! The client against a live daemon.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/daemon.rs"]
mod daemon;
#[cfg(test)]
#[path = "common/client.rs"]
mod running;

#[cfg(test)]
mod cases {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use futures_util::future::BoxFuture;
    use kira_runner_client::{BoxError, DialError, Error, Handler, SeqStore, State};
    use kira_runner_journal::Kind;
    use kira_runner_proto::Message;
    use kira_runner_proto::message::{CODE_CONFLICT, MODE_PTY, Record, SpawnSpec};
    use kira_runner_testkit::client::{MemStore, client, pipe_spec, unix, wait_for};
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::link::{FaultyTransport, Plan};
    use kira_runner_testkit::scenario::{LIMIT, finished, peer_options, wait_info};
    use tokio::time::{sleep, timeout};

    use super::common::case;
    use super::daemon;
    use super::running::run;

    const WAIT: Duration = Duration::from_secs(10);

    /// A link cut mid-session reconnects, reattaches from the next seq, and the handler still sees
    /// every seq once and in order, ending with the exit.
    #[test]
    fn reconnect_resumes_without_gaps_or_repeats() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let transport = FaultyTransport::new(unix(dir.path()), 0, |_| Plan::default());
            let store = Arc::new(MemStore::default());
            let states = Arc::new(Mutex::new(Vec::new()));
            let seen = states.clone();
            let c = run(client(
                Arc::new(transport.clone()),
                store.clone(),
                |config| {
                    config.on_state = Some(Arc::new(move |state, _| {
                        seen.lock().unwrap().push(state);
                    }));
                },
            ));
            let script = "for i in 1 2 3 4 5 6 7 8 9 10; do echo line$i; sleep 0.05; done";
            c.start(pipe_spec("s1", script)).await.unwrap();
            let ledger = Arc::new(Ledger::default());
            let session = c.open("s1", ledger.clone()).await.unwrap();
            wait_for(WAIT, "first records", || ledger.count() >= 3)
                .await
                .unwrap();
            transport.cut_last();
            finished(&session, WAIT).await.unwrap();
            assert!(session.error().is_none(), "{:?}", session.error());
            assert!(states.lock().unwrap().contains(&State::Reconnecting));
            ledger.check(true).unwrap();
            let last = ledger.entries().pop().expect("records");
            assert_eq!((last.kind, last.seq), (Kind::Exit, session.last()));
            assert_eq!(store.get("s1"), session.last());
            c.close().await;
            daemon.close().await;
        });
    }

    /// Repeated and stale seqs never reach the handler, and the stored seq never moves back.
    #[test]
    fn apply_drops_seen_seqs() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let store = Arc::new(MemStore::default());
            store.set_last_seq("s1", 3).await.unwrap();
            let older: Mutex<Option<Record>> = Mutex::new(None);
            let c = run(client(
                Arc::new(unix(dir.path())),
                store.clone(),
                |config| {
                    config.intercept = Some(Arc::new(move |message| {
                        let Message::Record(record) = message else {
                            return vec![message];
                        };
                        let mut out: Vec<Message> =
                            vec![record.clone().into(), record.clone().into()];
                        if let Some(before) = older.lock().unwrap().replace(record) {
                            out.push(before.into());
                        }
                        out
                    }));
                },
            ));
            let script = "for i in 1 2 3 4 5 6 7 8; do echo line$i; done";
            c.start(pipe_spec("s1", script)).await.unwrap();
            // A cursor the session has not reached yet is refused.
            let conn = c.wait().await.unwrap();
            wait_info(&conn, "s1", "the exit", |info| !info.running)
                .await
                .unwrap();
            drop(conn);
            let ledger = Arc::new(Ledger::default());
            let session = c.open("s1", ledger.clone()).await.unwrap();
            finished(&session, WAIT).await.unwrap();
            assert!(session.error().is_none(), "{:?}", session.error());
            let applied: Vec<u64> = ledger.entries().iter().map(|entry| entry.seq).collect();
            assert!(applied.len() > 5, "applied {applied:?}");
            assert_eq!(applied, (4..=session.last()).collect::<Vec<_>>());
            assert_eq!(store.get("s1"), session.last());
            c.close().await;
            daemon.close().await;
        });
    }

    /// With no daemon the client goes offline and keeps dialing; the daemon appearing brings it
    /// back.
    #[test]
    fn offline_then_connected() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let states = Arc::new(Mutex::new(Vec::new()));
            let seen = states.clone();
            let c = run(client(
                Arc::new(unix(dir.path())),
                Arc::new(MemStore::default()),
                |config| {
                    config.on_state = Some(Arc::new(move |state, _| {
                        seen.lock().unwrap().push(state);
                    }));
                },
            ));
            wait_for(WAIT, "offline", || c.state().0 == State::Offline)
                .await
                .unwrap();
            let refused = c.files("/").stat("etc").await;
            assert!(matches!(refused, Err(Error::NotLinked)), "{refused:?}");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let conn = timeout(WAIT, c.wait()).await.unwrap().unwrap();
            assert_eq!(conn.info().runner_version, "chaos");
            assert!(states.lock().unwrap().contains(&State::Offline));
            drop(conn);
            c.close().await;
            daemon.close().await;
        });
    }

    /// A runner that refuses our protocol is permanent: failed state, no retry.
    #[test]
    fn version_mismatch_fails() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let c = run(client(
                Arc::new(unix(dir.path())),
                Arc::new(MemStore::default()),
                |config| {
                    config.options.proto = 99;
                    config.options.min_proto = 99;
                },
            ));
            wait_for(WAIT, "failed", || c.state().0 == State::Failed)
                .await
                .unwrap();
            let opened = c.open("x", Arc::new(Ledger::default())).await;
            let Err(Error::Refused(error)) = opened else {
                panic!("open on a failed client was not refused");
            };
            assert!(matches!(*error, DialError::Handshake(_)), "{error}");
            c.close().await;
            daemon.close().await;
        });
    }

    /// A second client attaching a session supersedes the first. Forget refuses a running session
    /// and works after its exit.
    #[test]
    fn supersede_and_forget() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let transport = || Arc::new(unix(dir.path()));
            let a = run(client(transport(), Arc::new(MemStore::default()), |_| {}));
            let b = run(client(transport(), Arc::new(MemStore::default()), |_| {}));
            a.start(pipe_spec("s1", "sleep 0.3")).await.unwrap();
            let again = a.start(pipe_spec("s1", "sleep 0.3")).await.unwrap();
            assert!(!again.created, "a second spawn made a session");
            let first = a.open("s1", Arc::new(Ledger::default())).await.unwrap();
            let twice = a.open("s1", Arc::new(Ledger::default())).await;
            assert!(matches!(twice, Err(Error::AlreadyOpen(_))));
            wait_for(WAIT, "first attach", || first.last() > 0)
                .await
                .unwrap();
            let second = b.open("s1", Arc::new(Ledger::default())).await.unwrap();
            finished(&first, WAIT).await.unwrap();
            assert!(matches!(first.error(), Some(Error::Superseded)));
            let running = b.forget("s1").await;
            assert!(
                matches!(&running, Err(Error::Runner(error)) if error.code == CODE_CONFLICT),
                "forget while running: {running:?}"
            );
            finished(&second, WAIT).await.unwrap();
            assert!(second.error().is_none(), "{:?}", second.error());
            second.forget().await.unwrap();
            second.forget().await.unwrap();
            assert!(b.list().await.unwrap().is_empty());
            a.close().await;
            b.close().await;
            daemon.close().await;
        });
    }

    /// Input, close-input, resize, signal, hook env and hook reply reach the runner through a live
    /// session; closing a session detaches without touching its agent.
    #[test]
    fn session_controls() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let c = run(client(
                Arc::new(unix(dir.path())),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            let cat = SpawnSpec {
                argv: vec!["cat".to_owned()],
                ..pipe_spec("cat", "")
            };
            c.start(cat).await.unwrap();
            let ledger = Arc::new(Ledger::default());
            let cat = c.open("cat", ledger.clone()).await.unwrap();
            assert_eq!(cat.id(), "cat");
            c.wait().await.unwrap();
            cat.input(b"hello\n".to_vec()).await.unwrap();
            wait_for(WAIT, "echoed input", || ledger.saw("hello"))
                .await
                .unwrap();
            cat.close_input().await.unwrap();
            finished(&cat, WAIT).await.unwrap();
            assert!(cat.error().is_none(), "{:?}", cat.error());

            let spec = SpawnSpec {
                session: "pty".to_owned(),
                mode: MODE_PTY.to_owned(),
                argv: vec!["sleep".to_owned(), "30".to_owned()],
                cols: 80,
                rows: 24,
                ..SpawnSpec::default()
            };
            c.start(spec).await.unwrap();
            let pty = c.open("pty", Arc::new(Ledger::default())).await.unwrap();
            wait_for(WAIT, "the pty attach", || pty.last() > 0)
                .await
                .unwrap();
            pty.resize(100, 30).await.unwrap();
            // No hook waits, so the daemon drops the reply.
            pty.hook_reply(1, b"{}".to_vec()).await.unwrap();
            let env = c.hook_env("pty").await.unwrap();
            assert!(!env.socket.is_empty() && !env.token.is_empty());
            pty.signal(15).await.unwrap();
            finished(&pty, WAIT).await.unwrap();

            c.start(pipe_spec("quiet", "sleep 30")).await.unwrap();
            let quiet = c.open("quiet", Arc::new(Ledger::default())).await.unwrap();
            quiet.close();
            finished(&quiet, WAIT).await.unwrap();
            assert!(matches!(quiet.error(), Some(Error::Closed)));
            let live = c.live().await.unwrap();
            assert!(live.iter().any(|info| info.session == "quiet"), "{live:?}");
            assert_eq!(State::Offline.to_string(), "offline");
            c.stop_all(Duration::ZERO, false).await.unwrap();
            c.close().await;
            daemon.close().await;
        });
    }

    struct Slow;

    impl Handler for Slow {
        fn apply<'a>(&'a self, _: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
            Box::pin(async {
                sleep(Duration::from_secs(3)).await;
                Ok(())
            })
        }
    }

    /// A handler that takes 3 s holds neither another session's records nor a call.
    #[test]
    fn slow_handler_holds_no_one() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let c = run(client(
                Arc::new(unix(dir.path())),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            c.start(pipe_spec("slow", "echo one; sleep 30"))
                .await
                .unwrap();
            let slow = c.open("slow", Arc::new(Slow)).await.unwrap();
            wait_for(WAIT, "the slow attach", || c.state().0 == State::Connected)
                .await
                .unwrap();
            // Long enough for the slow handler to hold its record.
            sleep(Duration::from_millis(300)).await;
            c.start(pipe_spec("quick", "echo two")).await.unwrap();
            let ledger = Arc::new(Ledger::default());
            let quick = c.open("quick", ledger.clone()).await.unwrap();
            let both = async {
                finished(&quick, LIMIT).await.unwrap();
                c.list().await.unwrap();
            };
            timeout(Duration::from_secs(2), both)
                .await
                .expect("the slow handler held another session or a call");
            assert!(ledger.saw("two"));
            assert_eq!(slow.last(), 0, "the slow handler finished early");
            c.stop_all(Duration::ZERO, false).await.unwrap();
            c.close().await;
            daemon.close().await;
        });
    }
}
