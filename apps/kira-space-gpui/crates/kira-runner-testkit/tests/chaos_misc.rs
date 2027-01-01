//! Clock jumps, version ranges, racing attaches, a slow reader and resource use.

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
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use futures_util::future::join_all;
    use kira_runner_client::daemon::lock_free;
    use kira_runner_client::{DialError, Error, Session, State};
    use kira_runner_journal::Kind;
    use kira_runner_proto::message::{MODE_PIPE, MODE_PTY, SpawnSpec};
    use kira_runner_proto::{CURRENT_PROTO, HandshakeError};
    use kira_runner_testkit::client::{MemStore, client, hooks, pipe_spec, stats, unix, wait_for};
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::link::{FaultyTransport, Plan};
    use kira_runner_testkit::proc::{Proc, child_pgid, no_stray_groups, rss};
    use kira_runner_testkit::program::{Kind as Program, PeerOptions};
    use kira_runner_testkit::scenario::{
        Hold, LIMIT, LINES, finished, line_script, peer_options, post_hooks, want_lines,
    };
    use kira_runner_testkit::seeds;
    use tokio::time::{sleep, timeout};

    use super::common::case;
    use super::daemon;
    use super::running::{Running, run};

    const WAIT: Duration = Duration::from_secs(10);
    /// Several idle ticks of a daemon with a 2 s idle timeout.
    const TICKS: Duration = Duration::from_millis(700);

    fn desktop(state: &Path) -> Running {
        run(client(
            Arc::new(unix(state)),
            Arc::new(MemStore::default()),
            |_| {},
        ))
    }

    async fn say(session: &Session, ledger: &Ledger, line: &str) {
        session
            .input(format!("{line}\n").into_bytes())
            .await
            .unwrap();
        wait_for(WAIT, "the echo", || ledger.saw(line))
            .await
            .unwrap();
    }

    /// The daemon's clock jumps 2 h forward and 1 h back under a live session: no idle exit and
    /// seqs stay dense. It exits only once nothing is live and the clock passes the idle timeout.
    #[test]
    fn chaos_clock_jump() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let mut options = peer_options();
            options.idle_ms = 2000;
            let mut daemon = daemon::start(dir.path(), options).await;
            let c = desktop(dir.path());
            let cat = SpawnSpec {
                argv: vec!["cat".to_owned()],
                ..pipe_spec("s1", "")
            };
            c.start(cat).await.unwrap();
            let ledger = Arc::new(Ledger::default());
            let session = c.open("s1", ledger.clone()).await.unwrap();
            say(&session, &ledger, "before").await;
            for (name, millis) in [("forward", 7_200_000), ("back", -3_600_000)] {
                daemon.jump(millis).await.unwrap();
                sleep(TICKS).await;
                assert!(
                    !lock_free(dir.path()),
                    "idle exit under a live session, {name}"
                );
                say(&session, &ledger, name).await;
            }
            session.close_input().await.unwrap();
            finished(&session, WAIT).await.unwrap();
            ledger.check(true).unwrap();
            c.close().await;
            sleep(TICKS).await;
            assert!(!lock_free(dir.path()), "idle exit with no clock movement");
            daemon.jump(5000).await.unwrap();
            wait_for(WAIT, "the idle exit", || lock_free(dir.path()))
                .await
                .unwrap();
            daemon.close().await;
        });
    }

    /// A client whose range excludes the runner's protocol is refused: a failed state naming the
    /// reason, and `wait` and `open` return it. A range that includes it connects.
    #[test]
    fn chaos_version_mismatch() {
        case(async {
            let dir = tempfile::tempdir().expect("dir");
            let daemon = daemon::start(dir.path(), peer_options()).await;
            let refused = |error: &Error| {
                matches!(
                    error,
                    Error::Refused(error) if matches!(
                        &**error,
                        DialError::Handshake(HandshakeError::Rejected { reason, .. })
                            if reason.contains("not supported")
                    )
                )
            };
            for (name, proto, min_proto, fails) in [
                ("future proto only", 99, 99, true),
                ("min above the runner", 100, 2, true),
                ("range includes the runner", 99, 1, false),
            ] {
                let c = run(client(
                    Arc::new(unix(dir.path())),
                    Arc::new(MemStore::default()),
                    |config| {
                        config.options.proto = proto;
                        config.options.min_proto = min_proto;
                    },
                ));
                let waited = timeout(WAIT, c.wait()).await.expect(name);
                if fails {
                    assert!(matches!(&waited, Err(error) if refused(error)), "{name}");
                    assert_eq!(c.state().0, State::Failed, "{name}");
                    let opened = c.open("x", Arc::new(Ledger::default())).await;
                    assert!(matches!(&opened, Err(error) if refused(error)), "{name}");
                } else {
                    assert_eq!(waited.expect(name).info().proto, CURRENT_PROTO, "{name}");
                }
                c.close().await;
            }
            daemon.close().await;
        });
    }

    /// Two desktops attach the same live session at once, 50 times over. Each time exactly one
    /// wins, dense through the exit; the other is superseded with a dense prefix.
    #[test]
    fn chaos_concurrent_attach() {
        case(async {
            seeds::each("chaos_concurrent_attach", 1, async |_, mut rng| {
                const SESSIONS: usize = 50;
                let dir = tempfile::tempdir().expect("dir");
                // 100 streams on a loaded machine: a short drain grace would cut a slow pump.
                let mut options = peer_options();
                options.drain_grace_ms = 20_000;
                let daemon = daemon::start(dir.path(), options).await;
                let a = desktop(dir.path());
                let b = desktop(dir.path());
                let script =
                    "read go; i=0; while [ $i -lt 40 ]; do echo l$i; i=$((i+1)); sleep 0.01; done";
                let ids: Vec<String> = (0..SESSIONS).map(|i| format!("c{i}")).collect();
                for id in &ids {
                    a.start(pipe_spec(id, script)).await.unwrap();
                }
                let pairs = join_all(ids.iter().map(|id| {
                    let jitter = Duration::from_micros(rng.u64(0..3000));
                    let (a, b) = (&a, &b);
                    async move {
                        let first = Arc::new(Ledger::default());
                        let second = Arc::new(Ledger::default());
                        let (x, y) = tokio::join!(a.open(id, first.clone()), async {
                            sleep(jitter).await;
                            b.open(id, second.clone()).await
                        });
                        [(x.unwrap(), first), (y.unwrap(), second)]
                    }
                }))
                .await;
                // Both attaches are in place once one side of a pair was superseded.
                wait_for(LIMIT, "one side of every pair superseded", || {
                    pairs
                        .iter()
                        .all(|pair| pair.iter().any(|(s, _)| s.is_done()))
                })
                .await
                .unwrap();
                for pair in &pairs {
                    let (live, _) = pair
                        .iter()
                        .find(|(s, _)| !s.is_done())
                        .expect("a live side");
                    live.input(b"go\n".to_vec()).await.unwrap();
                }
                for (i, pair) in pairs.iter().enumerate() {
                    let mut winners = 0;
                    for (session, ledger) in pair {
                        finished(session, LIMIT).await.unwrap();
                        ledger.check(true).unwrap();
                        match session.error() {
                            None => {
                                winners += 1;
                                let lines = ledger.texts(Kind::Line).len();
                                assert_eq!((lines, ledger.exits().len()), (40, 1), "session {i}");
                            }
                            Some(Error::Superseded) => {}
                            Some(other) => panic!("session {i}: attach ended with {other}"),
                        }
                    }
                    assert_eq!(winners, 1, "session {i}");
                }
                a.close().await;
                b.close().await;
                daemon.close().await;
            })
            .await
            .unwrap();
        });
    }

    fn dir_size(dir: &Path) -> u64 {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return 0;
        };
        entries
            .flatten()
            .map(|entry| match entry.metadata() {
                Ok(meta) if meta.is_dir() => dir_size(&entry.path()),
                Ok(meta) => meta.len(),
                Err(_) => 0,
            })
            .sum()
    }

    /// A desktop that reads 1 KiB/s while an agent writes 50 MiB: the agent is not held back, the
    /// daemon's memory and disk stay bounded, a neighbour keeps flowing, and hooks posted during
    /// the flood all survive for the next desktop to replay.
    #[test]
    fn chaos_slow_consumer() {
        case(async {
            const RSS_GROWTH: u64 = 160 << 20;
            let home = tempfile::tempdir().expect("home");
            let daemon = Proc::new(home.path(), Program::Released).await.unwrap();
            let fast = run(client(
                Arc::new(daemon.transport()),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            let hold = Hold::new(home.path(), "heavy");
            let flood = "dd if=/dev/zero bs=1048576 count=50 2>/dev/null | tr '\\0' a";
            let heavy = SpawnSpec {
                session: "heavy".to_owned(),
                mode: MODE_PTY.to_owned(),
                argv: vec!["sh".to_owned(), "-c".to_owned(), hold.after(flood)],
                cols: 200,
                rows: 50,
                ..SpawnSpec::default()
            };
            fast.start(heavy).await.unwrap();
            let pid = daemon.pid().unwrap();
            let base = rss(pid).unwrap();
            let throttled = FaultyTransport::new(daemon.transport(), 0, |_| Plan {
                read_rate: 1024,
                ..Plan::default()
            });
            let slow = run(client(
                Arc::new(throttled),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            let slow_ledger = Arc::new(Ledger::default());
            let _behind = slow.open("heavy", slow_ledger.clone()).await.unwrap();
            // A neighbour that must keep flowing while the slow reader stalls.
            fast.start(pipe_spec("light", &line_script(LINES)))
                .await
                .unwrap();
            let light = Arc::new(Ledger::default());
            let light_session = fast.open("light", light.clone()).await.unwrap();
            let conn = fast.wait().await.unwrap();
            let posts = hooks(conn.clone()).await.unwrap();
            let posted = post_hooks(&posts, "heavy", 20, true).await;
            hold.release().unwrap();
            posted.unwrap();
            finished(&light_session, LIMIT).await.unwrap();
            light.check(true).unwrap();
            assert_eq!(light.texts(Kind::Line), want_lines(LINES));
            let done = async {
                loop {
                    let list = conn.list().await.unwrap();
                    if list.iter().any(|s| s.session == "heavy" && !s.running) {
                        break;
                    }
                    sleep(Duration::from_millis(50)).await;
                }
            };
            timeout(Duration::from_secs(180), done)
                .await
                .expect("the slow reader held the agent back");
            let got = slow_ledger.count();
            assert!(
                got <= 2000,
                "the slow reader got {got} records; it was not slow"
            );
            let now = rss(pid).unwrap();
            assert!(
                now <= base + RSS_GROWTH,
                "daemon RSS grew from {base} to {now}"
            );
            let size = dir_size(&daemon.state.join("journal").join("heavy"));
            println!("rss {base} -> {now}, journal {size}, slow reader {got} records");
            assert!(size <= 24 << 20, "heavy journal is {size} bytes");
            drop(conn);
            slow.close().await;

            // The next desktop replays: a retention gap, every hook once in order, one exit.
            let replay = run(client(
                Arc::new(daemon.transport()),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            let ledger = Arc::new(Ledger::default());
            let session = replay.open("heavy", ledger.clone()).await.unwrap();
            finished(&session, Duration::from_secs(120)).await.unwrap();
            ledger.check(false).unwrap();
            ledger.hooks_delivered(&posts.acked("heavy")).unwrap();
            assert_eq!(ledger.exits().len(), 1);
            assert!(!ledger.gaps().is_empty(), "no retention gap");
            drop(posts);
            replay.close().await;
            fast.close().await;
        });
    }

    /// Connect, run a session, forget it and disconnect, twenty times: the daemon's goroutine and
    /// descriptor counts return to where they started, and no agent process remains.
    #[test]
    fn chaos_daemon_leaks() {
        case(async {
            let home = tempfile::tempdir().expect("home");
            let daemon = Proc::new(home.path(), Program::SuitePeer).await.unwrap();
            let options = PeerOptions {
                debug: true,
                ..PeerOptions::default()
            };
            options.write(&daemon.state).unwrap();
            let transport = daemon.transport();
            let first = run(client(
                Arc::new(daemon.transport()),
                Arc::new(MemStore::default()),
                |_| {},
            ));
            first.wait().await.unwrap();
            first.close().await;
            let mut base = stats(&transport).await.unwrap();
            let settles = kira_base::clock::deadline(WAIT);
            while base.live != 0 {
                assert!(
                    kira_base::clock::deadline(Duration::ZERO) < settles,
                    "never settled"
                );
                sleep(Duration::from_millis(5)).await;
                base = stats(&transport).await.unwrap();
            }
            let mut groups = Vec::new();
            for i in 0..20 {
                let c = run(client(
                    Arc::new(daemon.transport()),
                    Arc::new(MemStore::default()),
                    |_| {},
                ));
                let id = format!("leak{i}");
                let mode = if i % 2 == 0 { MODE_PIPE } else { MODE_PTY };
                let spec = SpawnSpec {
                    mode: mode.to_owned(),
                    cols: 80,
                    rows: 24,
                    ..pipe_spec(&id, "echo hi; sleep 0.05")
                };
                c.start(spec).await.unwrap();
                groups.extend(child_pgid(&daemon.state, &id));
                let session = c.open(&id, Arc::new(Ledger::default())).await.unwrap();
                finished(&session, LIMIT).await.unwrap();
                session.forget().await.unwrap();
                c.close().await;
            }
            let settles = kira_base::clock::deadline(Duration::from_secs(20));
            loop {
                let now = stats(&transport).await.unwrap();
                if now.fds <= base.fds + 1
                    && now.goroutines <= base.goroutines + 2
                    && now.sessions == 0
                {
                    break;
                }
                assert!(
                    kira_base::clock::deadline(Duration::ZERO) < settles,
                    "fds {} -> {}, goroutines {} -> {}, sessions {}",
                    base.fds,
                    now.fds,
                    base.goroutines,
                    now.goroutines,
                    now.sessions
                );
                sleep(Duration::from_millis(20)).await;
            }
            no_stray_groups(&groups).await.unwrap();
        });
    }
}
