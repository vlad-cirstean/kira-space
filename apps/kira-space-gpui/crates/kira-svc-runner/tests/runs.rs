//! Headless runs against a real daemon in this process.

#[cfg(test)]
mod cases {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use futures_util::future::BoxFuture;
    use kira_process::run::{Env, Exit, own_env};
    use kira_runner_client::{BoxError, Client, Config, Options, SeqStore};
    use kira_runner_daemon::config::Config as DaemonConfig;
    use kira_runner_daemon::server::{Server, lock_state};
    use kira_runner_proto::transport::UnixSocket;
    use kira_svc_agents::spawn::{Child, ChildIo, Reattachable, SpawnError, Spawner};
    use kira_svc_runner::launch::RunKind;
    use kira_svc_runner::rows::{LOCAL_HOST_ID, Row, Rows};
    use kira_svc_runner::runs::{Gone, Remote, Run, RunHost};
    use tokio::time::{sleep, timeout};
    use tokio_util::sync::CancellationToken;

    const LIMIT: Duration = Duration::from_secs(30);

    #[derive(Default)]
    struct Table {
        rows: Mutex<HashMap<String, Row>>,
        seqs: Mutex<HashMap<String, u64>>,
    }

    impl Table {
        fn seq(&self, session: &str) -> u64 {
            *self.seqs.lock().unwrap().get(session).unwrap_or(&0)
        }

        fn len(&self) -> usize {
            self.rows.lock().unwrap().len()
        }
    }

    fn ready<'a, T: Send + 'a>(value: T) -> BoxFuture<'a, Result<T, BoxError>> {
        Box::pin(std::future::ready(Ok(value)))
    }

    impl SeqStore for Table {
        fn last_seq<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<u64, BoxError>> {
            ready(self.seq(session))
        }

        fn set_last_seq<'a>(
            &'a self,
            session: &'a str,
            seq: u64,
        ) -> BoxFuture<'a, Result<(), BoxError>> {
            self.seqs.lock().unwrap().insert(session.to_owned(), seq);
            ready(())
        }
    }

    impl Rows for Table {
        fn put(&self, row: Row) -> BoxFuture<'_, Result<(), BoxError>> {
            self.rows.lock().unwrap().insert(row.session.clone(), row);
            ready(())
        }

        fn get<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<Option<Row>, BoxError>> {
            ready(self.rows.lock().unwrap().get(session).cloned())
        }

        fn delete<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<(), BoxError>> {
            self.rows.lock().unwrap().remove(session);
            ready(())
        }
    }

    /// Stands for a host: the daemon of the test behind another shell and shipped files.
    struct Host {
        desktop: Env,
        script: String,
        unshipped: AtomicBool,
    }

    impl Remote for Host {
        fn shell(&self) -> &str {
            ""
        }

        fn desktop_env(&self) -> &Env {
            &self.desktop
        }

        fn ship<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<String, BoxError>> {
            ready(self.script.clone())
        }

        fn unship<'a>(&'a self, _: &'a str) -> BoxFuture<'a, ()> {
            self.unshipped.store(true, Ordering::SeqCst);
            Box::pin(std::future::ready(()))
        }
    }

    struct Fixture {
        client: Client,
        table: Arc<Table>,
        host: Option<Arc<Host>>,
    }

    impl RunHost for Fixture {
        fn id(&self) -> &str {
            LOCAL_HOST_ID
        }

        fn version(&self) -> &str {
            "test"
        }

        fn client(&self) -> Client {
            self.client.clone()
        }

        fn older<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Option<Client>, BoxError>> {
            ready(None)
        }

        fn rows(&self) -> &dyn Rows {
            self.table.as_ref()
        }

        fn remote(&self) -> Option<&dyn Remote> {
            self.host.as_deref().map(|host| host as &dyn Remote)
        }
    }

    struct Runner {
        server: Server,
        fixture: Arc<Fixture>,
        table: Arc<Table>,
        dir: tempfile::TempDir,
    }

    async fn runner(host: Option<Arc<Host>>) -> Runner {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir(&state).unwrap();
        let lock = lock_state(&state).unwrap().unwrap();
        let mut config = DaemonConfig::new(state, "test".to_owned());
        config.probe_shell = false;
        let server = Server::start(config, lock).await.unwrap();
        let table = Arc::new(Table::default());
        let (client, driver) = Client::new(Config {
            transport: Arc::new(UnixSocket {
                path: server.sock_path().to_owned(),
            }),
            options: Options::default(),
            store: table.clone(),
            backoff: None,
            offline_after: 0,
            on_state: None,
            intercept: None,
        });
        tokio::spawn(driver);
        let fixture = Arc::new(Fixture {
            client,
            table: table.clone(),
            host,
        });
        Runner {
            server,
            fixture,
            table,
            dir,
        }
    }

    impl Runner {
        fn run(&self, id: &str, detach: bool) -> Run {
            Run::new(self.fixture.clone(), id, RunKind::Run, move || detach)
        }

        async fn close(self) {
            self.fixture.client.close().await;
            self.server.close().await;
        }
    }

    #[derive(Clone, Default)]
    struct Output(Arc<Mutex<Vec<u8>>>);

    impl Output {
        fn sink(&self) -> impl FnMut(&[u8]) + Send + use<> {
            let held = self.0.clone();
            move |bytes: &[u8]| held.lock().unwrap().extend_from_slice(bytes)
        }

        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }

        async fn until(&self, part: &str) {
            while !self.text().contains(part) {
                sleep(Duration::from_millis(5)).await;
            }
        }
    }

    struct Streams {
        out: Output,
        err: Output,
    }

    async fn run_to_end(
        run: &Run,
        cancel: &CancellationToken,
        words: &[&str],
        env: Env,
        prompt: &str,
        streams: &Streams,
    ) -> Result<Exit, SpawnError> {
        let (mut out, mut err) = (streams.out.sink(), streams.err.sink());
        let child = Child {
            argv: words.iter().map(OsString::from).collect(),
            env,
            dir: None,
            stdin: prompt.into(),
            io: ChildIo {
                stdout: &mut out,
                stderr: &mut err,
                timeout: LIMIT,
                grace: Duration::from_millis(200),
            },
            on_start: None,
        };
        timeout(LIMIT, run.run(cancel, child)).await.unwrap()
    }

    fn streams() -> Streams {
        Streams {
            out: Output::default(),
            err: Output::default(),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_run_reads_its_prompt_joins_long_lines_and_leaves_nothing() {
        let runner = runner(None).await;
        let run = runner.run("long", false);
        let streams = streams();
        let script = "read p; echo \"$p\"; head -c 200000 /dev/zero | tr '\\0' a; echo; \
                      echo bad >&2; exit 3";
        let exit = run_to_end(
            &run,
            &CancellationToken::new(),
            &["/bin/sh", "-c", script],
            own_env(),
            "hello\n",
            &streams,
        )
        .await
        .unwrap();
        assert_eq!(
            (exit.code, exit.cancelled, exit.timed_out),
            (3, false, false)
        );
        assert_eq!(
            streams.out.text(),
            format!("hello\n{}\n", "a".repeat(200_000))
        );
        assert_eq!(streams.err.text(), "bad\n");
        assert_eq!(runner.table.len(), 0);
        assert!(runner.fixture.client.list().await.unwrap().is_empty());

        let mut drop_line = |_: &[u8]| {};
        let mut drop_error = |_: &[u8]| {};
        let io = ChildIo {
            stdout: &mut drop_line,
            stderr: &mut drop_error,
            timeout: LIMIT,
            grace: Duration::ZERO,
        };
        let followed = run.follow(&CancellationToken::new(), io).await;
        assert!(matches!(followed, Err(SpawnError::Failed(error)) if error.is::<Gone>()));
        runner.close().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_quit_leaves_the_child_and_a_follow_reads_the_rest() {
        let runner = runner(None).await;
        let gap = Arc::new(AtomicBool::new(false));
        let seen = gap.clone();
        let run = runner
            .run("kept", true)
            .on_gap(move || seen.store(true, Ordering::SeqCst));
        let go = runner.dir.path().join("go");
        let script = format!(
            "echo one; while [ ! -e '{}' ]; do sleep 0.02; done; echo two",
            go.display()
        );
        let words = ["/bin/sh", "-c", script.as_str()];
        let cancel = CancellationToken::new();
        let first = streams();
        let quit = async {
            first.out.until("one").await;
            // The spawn record and the line: both counted as read.
            while runner.table.seq("kept") < 2 {
                sleep(Duration::from_millis(5)).await;
            }
            cancel.cancel();
        };
        let (left, ()) = tokio::join!(
            run_to_end(&run, &cancel, &words, own_env(), "", &first),
            quit
        );
        assert!(matches!(left, Err(SpawnError::Detached)));
        assert_eq!(runner.table.len(), 1);

        std::fs::write(&go, "").unwrap();
        let second = streams();
        let (mut out, mut err) = (second.out.sink(), second.err.sink());
        let io = ChildIo {
            stdout: &mut out,
            stderr: &mut err,
            timeout: LIMIT,
            grace: Duration::ZERO,
        };
        let cancel = CancellationToken::new();
        let exit = timeout(LIMIT, run.follow(&cancel, io))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(exit.code, 0);
        assert_eq!(second.out.text(), "two\n");
        assert!(!gap.load(Ordering::SeqCst));
        assert_eq!(runner.table.len(), 0);
        runner.close().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_cancel_kills_a_child_that_ignores_term() {
        let runner = runner(None).await;
        let run = runner.run("stuck", false);
        let cancel = CancellationToken::new();
        let seen = streams();
        let words = ["/bin/sh", "-c", "trap '' TERM; echo up; sleep 60"];
        let stop = async {
            seen.out.until("up").await;
            cancel.cancel();
        };
        let (exit, ()) = tokio::join!(
            run_to_end(&run, &cancel, &words, own_env(), "", &seen),
            stop
        );
        let exit = exit.unwrap();
        assert_eq!(
            (exit.code, exit.cancelled, exit.timed_out),
            (-1, true, false)
        );
        assert_eq!(runner.table.len(), 0);
        runner.close().await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_host_run_takes_the_hosts_shell_and_only_the_callers_variables() {
        let desktop: Env = vec![("KIRA_TEST_DESKTOP".into(), "here".into())];
        let host = Arc::new(Host {
            desktop: desktop.clone(),
            script: "echo \"$KIRA_TEST_RUN ${KIRA_TEST_DESKTOP-unset}\"".to_owned(),
            unshipped: AtomicBool::new(false),
        });
        let runner = runner(Some(host.clone())).await;
        let run = runner.run("host", false);
        let mut env = desktop;
        env.push(("KIRA_TEST_RUN".into(), "7".into()));
        let streams = streams();
        let exit = run_to_end(
            &run,
            &CancellationToken::new(),
            &["/desktop/only/shell", "-c", "/desktop/only/file"],
            env,
            "",
            &streams,
        )
        .await
        .unwrap();
        assert_eq!(exit.code, 0);
        assert_eq!(streams.out.text(), "7 unset\n");
        assert!(host.unshipped.load(Ordering::SeqCst));
        runner.close().await;
    }
}
