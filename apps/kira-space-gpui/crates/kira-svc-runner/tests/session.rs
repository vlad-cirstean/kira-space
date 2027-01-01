//! A runner session as a terminal's backend, against a real daemon in this process.

#[cfg(test)]
mod common;

#[cfg(test)]
mod cases {
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use kira_process::run::own_env;
    use kira_svc_runner::launch::{self, Environment, Terminal, Work};
    use kira_svc_runner::rows::{LOCAL_HOST_ID, Row, Rows};
    use kira_svc_runner::session::{AgentSession, Attach};
    use kira_svc_terminal::backend::{Backend, CloseCause, Exit, OnData, Size, Timings};
    use tokio::time::{sleep, timeout};

    use super::common::{LIMIT, Runner, runner, serve};

    const SIZE: Size = Size { cols: 80, rows: 24 };

    #[derive(Clone, Default)]
    struct Output(Arc<Mutex<Vec<u8>>>);

    impl Output {
        fn sink(&self) -> OnData {
            let held = self.0.clone();
            Box::new(move |bytes| held.lock().unwrap().extend_from_slice(&bytes))
        }

        async fn until(&self, part: &str) {
            let seen = async {
                while !String::from_utf8_lossy(&self.0.lock().unwrap()).contains(part) {
                    sleep(Duration::from_millis(5)).await;
                }
            };
            timeout(LIMIT, seen).await.expect("no such output");
        }
    }

    /// Starts `script` on a PTY of the runner and gives its pid.
    async fn start(runner: &Runner, id: &str, script: &str) -> i64 {
        let row = Row {
            session: id.to_owned(),
            host: LOCAL_HOST_ID.to_owned(),
            runner_version: "test".to_owned(),
            mode: kira_runner_proto::message::MODE_PTY,
            owner: id.to_owned(),
        };
        runner.table.put(row).await.unwrap();
        let env = own_env()
            .into_iter()
            .filter_map(|(name, value)| Some(format!("{}={}", name.to_str()?, value.to_str()?)))
            .collect();
        let dir = runner.dir.path().to_str().unwrap();
        let spec = launch::terminal(
            Terminal {
                session: id,
                dir,
                size: SIZE,
                argv: ["/bin/sh", "-c", script].map(str::to_owned).to_vec(),
                env: Environment::Local(env),
            },
            Work::Agent { provider: "fake" },
        );
        runner.fixture.client.start(spec).await.unwrap().pid
    }

    async fn open(runner: &Runner, id: &str, pid: i64, reattached: bool) -> Arc<AgentSession> {
        let attach = Attach {
            id: id.to_owned(),
            tag: Work::Agent { provider: "fake" }.tag(id),
            pid: Some(pid),
            reattached,
            quit_keeps: Box::new(|| true),
            timings: Timings::default(),
            hooks: None,
        };
        let client = &runner.fixture.client;
        let session = AgentSession::open(runner.fixture.clone(), client, attach);
        Arc::new(session.await.unwrap())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_quit_keeps_the_child_and_a_reattach_replays_and_redraws_it() {
        let runner = runner(None).await;
        let script = "trap 'stty size' WINCH; echo ready; while :; do sleep 0.02; done";
        let pid = start(&runner, "kept", script).await;
        let first = open(&runner, "kept", pid, false).await;
        assert_eq!(first.pid().unwrap().as_raw_nonzero().get() as i64, pid);
        let before = Output::default();
        let pump = tokio::spawn(first.pump(before.sink()));
        before.until("ready").await;
        timeout(LIMIT, first.stop(CloseCause::Quit)).await.unwrap();
        assert_eq!(timeout(LIMIT, pump).await.unwrap().unwrap(), Exit::Detached);
        assert_eq!(runner.table.len(), 1);

        let second = open(&runner, "kept", pid, true).await;
        let after = Output::default();
        let pump = tokio::spawn(second.pump(after.sink()));
        after.until("ready").await;
        let size = Size {
            cols: 100,
            rows: 30,
        };
        second.resize(size).await.unwrap();
        after.until("30 99").await;
        after.until("30 100").await;

        runner.fixture.client.close().await;
        assert_eq!(timeout(LIMIT, pump).await.unwrap().unwrap(), Exit::Detached);
        assert_eq!(runner.table.len(), 1);
        runner.server.close().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_close_kills_a_child_that_ignores_the_hang_up_and_leaves_nothing() {
        let runner = runner(None).await;
        let pid = start(&runner, "stuck", "trap '' HUP; echo up; sleep 60").await;
        let session = open(&runner, "stuck", pid, false).await;
        let output = Output::default();
        let pump = tokio::spawn(session.pump(output.sink()));
        output.until("up").await;
        timeout(LIMIT, session.stop(CloseCause::User))
            .await
            .unwrap();
        let exit = timeout(LIMIT, pump).await.unwrap().unwrap();
        assert_eq!((exit.code(), exit.error()), (-1, ""));
        assert_eq!(runner.table.len(), 0);
        assert!(runner.fixture.client.list().await.unwrap().is_empty());
        runner.close().await;
    }

    /// The state a daemon leaves when it dies with a child running.
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                copy(&entry.path(), &to.join(entry.file_name()));
            } else if kind.is_file() {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_exit_the_runner_lost_is_an_error() {
        let first = runner(None).await;
        start(&first, "lost", "echo up; sleep 60").await;
        // Written when the spawn is recorded.
        let dir = tempfile::tempdir().unwrap();
        copy(&first.dir.path().join("state"), &dir.path().join("state"));
        let second = serve(dir, first.table.clone(), None).await;

        let session = open(&second, "lost", 0, true).await;
        let pump = session.pump(Output::default().sink());
        let exit = timeout(LIMIT, pump).await.unwrap();
        assert_eq!(exit.code(), -1);
        assert_eq!(exit.error(), "agent runner: session ended without an exit");
        second.close().await;
        first.close().await;
    }
}
