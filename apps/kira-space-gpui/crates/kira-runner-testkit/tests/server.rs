//! The daemon as a whole, in this process: who may connect, when it leaves by itself, and what
//! the `--stdio` shim adds to a link.

#[cfg(test)]
mod harness;

#[cfg(test)]
mod cases {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::Duration;

    use kira_runner_daemon::config::Config;
    use kira_runner_daemon::server::{Server, lock_state};
    use kira_runner_journal::Kind;
    use kira_runner_proto::message::{self, Message, SpawnSpec};
    use kira_runner_proto::mux;
    use kira_runner_proto::payload::{self, ExitPayload, LinePayload};
    use kira_runner_proto::transport::{ByteStream, ProcessLink, Transport as _};
    use kira_runner_proto::{CURRENT_PROTO, client_handshake, read_frame, write_frame};
    use tokio::io::BufReader;
    use tokio::net::UnixStream;
    use tokio::task::JoinHandle;
    use tokio_util::sync::CancellationToken;

    use super::harness::test;

    const LIMIT: Duration = Duration::from_secs(30);
    const IDLE: Duration = Duration::from_millis(300);

    async fn serve(state: &Path, change: impl FnOnce(&mut Config)) -> Server {
        let lock = lock_state(state).expect("lock").expect("no other daemon");
        let mut config = Config::new(state.to_owned(), "test".to_owned());
        config.probe_shell = false;
        change(&mut config);
        Server::start(config, lock).await.expect("start")
    }

    struct Link {
        mux: mux::Session,
        driver: JoinHandle<()>,
        version: String,
    }

    impl Link {
        async fn close(self) {
            self.mux.close();
            self.driver.await.expect("driver");
        }
    }

    /// `None` when the daemon hangs up instead of answering the hello.
    async fn greet<L: ByteStream>(link: L) -> Option<Link> {
        let hello = message::Hello {
            proto: CURRENT_PROTO,
            min_proto: CURRENT_PROTO,
            ..message::Hello::default()
        };
        let greeted = tokio::time::timeout(LIMIT, client_handshake(link, hello));
        let (ack, link) = greeted.await.expect("an answer in time").ok()?;
        let (mux, driver) = mux::Session::client(link, mux::Config::default());
        Some(Link {
            mux,
            driver: tokio::spawn(driver),
            version: ack.runner_version,
        })
    }

    async fn dial(server: &Server) -> Option<Link> {
        let stream = UnixStream::connect(server.sock_path()).await.expect("dial");
        greet(stream).await
    }

    fn sh(script: &str) -> SpawnSpec {
        SpawnSpec {
            session: "s1".to_owned(),
            mode: "pipe".to_owned(),
            argv: ["sh", "-c", script].map(str::to_owned).to_vec(),
            ..SpawnSpec::default()
        }
    }

    async fn call(stream: &mut BufReader<mux::Stream>, ask: Message) -> Message {
        write_frame(stream.get_mut(), &ask).await.expect("send");
        let read = tokio::time::timeout(LIMIT, read_frame(stream));
        read.await.expect("a reply in time").expect("reply")
    }

    async fn spawn(stream: &mut BufReader<mux::Stream>, req: u64, spec: SpawnSpec) -> Message {
        call(stream, message::Spawn::new(req, spec).into()).await
    }

    /// A record without its time of day.
    fn describe(record: &message::Record) -> String {
        let seq = record.seq;
        match record.kind {
            kind if kind == Kind::Line as u8 => {
                let line: LinePayload = payload::decode(&record.payload).expect("line");
                let text = String::from_utf8_lossy(&line.text);
                format!("{seq} line stream={} {text}", line.stream)
            }
            kind if kind == Kind::Exit as u8 => {
                let exit: ExitPayload = payload::decode(&record.payload).expect("exit");
                format!("{seq} exit {}", exit.code)
            }
            _ => format!("{seq} kind={}", record.kind),
        }
    }

    /// One scenario over a link, as the client sees it.
    async fn transcript(link: Link) -> Vec<String> {
        let mut control = BufReader::new(link.mux.open().expect("stream"));
        let mut out = vec![format!("version {}", link.version)];
        let spec = sh("echo one; echo two; exit 3");
        let Message::Spawned(spawned) = spawn(&mut control, 7, spec).await else {
            panic!("spawn not answered with Spawned");
        };
        out.push(format!(
            "spawned req={} created={}",
            spawned.req, spawned.created
        ));
        let refused = spawn(&mut control, 8, sh("true")).await;
        let Message::Error(refused) = refused else {
            panic!("conflicting spawn: {refused:?}");
        };
        out.push(format!("error req={} code={}", refused.req, refused.code));

        let mut stream = BufReader::new(link.mux.open().expect("stream"));
        let attach = message::Attach {
            session: "s1".to_owned(),
            from_seq: 1,
            ..message::Attach::default()
        };
        write_frame(stream.get_mut(), &attach.into())
            .await
            .expect("attach");
        loop {
            let read = tokio::time::timeout(LIMIT, read_frame(&mut stream));
            match read.await.expect("a frame in time").expect("frame") {
                Message::Record(record) => out.push(describe(&record)),
                Message::Detached(detached) => {
                    out.push(format!("detached {}", detached.reason));
                    break;
                }
                other => panic!("not a frame of an attach stream: {other:?}"),
            }
        }
        drop((stream, control));
        link.close().await;
        out
    }

    /// The peer uid is read from the kernel and gates the link: an allowed uid completes the
    /// handshake, a refused one is hung up on before any reply.
    #[test]
    fn peer_uid_check() {
        test(async || {
            let home = tempfile::tempdir().expect("home");
            let allow = Arc::new(AtomicBool::new(false));
            let seen = Arc::new(AtomicU32::new(u32::MAX));
            let server = serve(home.path(), |config| {
                let (allow, seen) = (Arc::clone(&allow), Arc::clone(&seen));
                config.peer_allowed = Arc::new(move |uid| {
                    seen.store(uid, Ordering::SeqCst);
                    allow.load(Ordering::SeqCst)
                });
            })
            .await;
            assert!(dial(&server).await.is_none(), "a refused uid got an answer");
            assert_eq!(
                seen.load(Ordering::SeqCst),
                rustix::process::getuid().as_raw()
            );
            allow.store(true, Ordering::SeqCst);
            let link = dial(&server).await.expect("the allowed uid");
            assert_eq!(link.version, "test");
            link.close().await;
            let mode = std::fs::metadata(server.sock_path()).expect("socket");
            assert_eq!(mode.permissions().mode() & 0o777, 0o600);
            server.close().await;
        });
    }

    #[test]
    fn idle_exit() {
        test(async || {
            let home = tempfile::tempdir().expect("home");
            let server = serve(home.path(), |config| config.idle_timeout = IDLE).await;
            let exit = server.exit();
            let sock = server.sock_path().to_owned();
            tokio::time::timeout(LIMIT, exit.cancelled())
                .await
                .expect("the idle daemon did not exit");
            assert!(server.idle_exited(), "exit not attributed to idle");
            let idled = server.run(&CancellationToken::new()).await;
            assert!(idled);
            assert!(!sock.exists(), "socket left behind");

            // The lock is free, and a client and then a live session hold the next daemon open.
            let server = serve(home.path(), |config| config.idle_timeout = IDLE).await;
            let exit = server.exit();
            let link = dial(&server).await.expect("link");
            let mut control = BufReader::new(link.mux.open().expect("stream"));
            let reply = spawn(&mut control, 1, sh("sleep 1")).await;
            assert!(matches!(reply, Message::Spawned(_)), "{reply:?}");
            tokio::time::sleep(IDLE * 2).await;
            assert!(!exit.is_cancelled(), "exited with a client connected");
            drop(control);
            link.close().await;
            tokio::time::sleep(IDLE).await;
            assert!(!exit.is_cancelled(), "exited with a live session");
            tokio::time::timeout(LIMIT, exit.cancelled())
                .await
                .expect("no idle exit after the last session ended");
            server.close().await;
        });
    }

    /// The stdio shim adds nothing: the same scenario over it and over the socket gives the same
    /// transcript, handshake included.
    #[test]
    fn stdio_shim_equivalence() {
        test(async || {
            let direct_home = tempfile::tempdir().expect("home");
            let direct = serve(direct_home.path(), |_| {}).await;
            let want = transcript(dial(&direct).await.expect("link")).await;
            direct.close().await;

            let home = tempfile::tempdir().expect("home");
            let server = serve(home.path(), |_| {}).await;
            let shim = ProcessLink {
                argv: vec![
                    std::env::var_os("CARGO_BIN_EXE_suite-runner").expect("the shim"),
                    "--stdio".into(),
                    "--state".into(),
                    home.path().into(),
                ],
                env: Vec::new(),
                tag: "stdio".to_owned(),
                stderr: None,
            };
            let dialed = shim.dial(&CancellationToken::new()).await.expect("shim");
            let process = tokio::spawn(dialed.driver);
            let got = transcript(greet(dialed.link).await.expect("link")).await;
            process.await.expect("the shim's driver");
            server.close().await;
            assert_eq!(got, want);
            assert!(want.len() >= 5, "transcript too short: {want:?}");
        });
    }
}
