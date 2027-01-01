//! Over `kira-runner --stdio`, the command a Docker host runs through `docker exec -i`.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/client.rs"]
mod running;

#[cfg(test)]
mod cases {
    use std::sync::Arc;
    use std::time::Duration;

    use kira_runner_journal::Kind;
    use kira_runner_proto::transport::ProcessLink;
    use kira_runner_testkit::client::{MemStore, client, pipe_spec};
    use kira_runner_testkit::ledger::Ledger;
    use kira_runner_testkit::link::{Fault, FaultyTransport};
    use kira_runner_testkit::proc::Proc;
    use kira_runner_testkit::program::{Kind as Program, runner};
    use kira_runner_testkit::scenario::{LIMIT, finished};
    use kira_runner_testkit::seeds;

    use super::common::case;
    use super::running::run;

    const LINES: usize = 30;

    /// With cuts, truncations, half-closes and partitions on the first links, the desktop still
    /// sees every record once and in order, and one exit. The agent lives in the daemon, so each
    /// new `--stdio` process reattaches it.
    #[test]
    fn proc_stdio_link_faults() {
        case(async {
            seeds::each("proc_stdio_link_faults", 4, async |_, rng| {
                let home = tempfile::tempdir().expect("home");
                let daemon = Proc::new(home.path(), Program::Released).await.unwrap();
                let exe = runner(Program::Released).await.unwrap();
                let inner = ProcessLink {
                    argv: vec![
                        exe.into(),
                        "--stdio".into(),
                        "--state".into(),
                        daemon.state.clone().into(),
                    ],
                    env: Vec::new(),
                    tag: "docker:test".to_owned(),
                    stderr: None,
                };
                let kinds = [
                    Fault::Cut,
                    Fault::Truncate,
                    Fault::HalfClose,
                    Fault::Partition,
                ];
                let faulty = FaultyTransport::random(inner, rng, 3, Duration::ZERO, &kinds);
                let c = run(client(
                    Arc::new(faulty.clone()),
                    Arc::new(MemStore::default()),
                    |_| {},
                ));
                let script = format!(
                    "i=0; while [ $i -lt {LINES} ]; do i=$((i+1)); echo line$i; sleep 0.02; done"
                );
                c.start(pipe_spec("s1", &script)).await.unwrap();
                let ledger = Arc::new(Ledger::default());
                let session = c.open("s1", ledger.clone()).await.unwrap();
                finished(&session, LIMIT).await.unwrap();
                assert!(session.error().is_none(), "{:?}", session.error());
                ledger.check(true).unwrap();
                let want: Vec<_> = (1..=LINES)
                    .map(|i| format!("line{i}").into_bytes())
                    .collect();
                assert_eq!(ledger.texts(Kind::Line), want);
                let exits = ledger.exits();
                assert!(
                    matches!(exits.as_slice(), [exit] if exit.code == 0),
                    "{exits:?}"
                );
                println!("dials={} fired={}", faulty.dials(), faulty.fired());
                c.close().await;
            })
            .await
            .unwrap();
        });
    }
}
