//! Processes as byte streams: the link to a daemon and the git service.

#[cfg(test)]
mod cases {
    use std::ffi::OsString;
    use std::io;
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use kira_process::{Env, own_env};
    use kira_runner_proto::message::Hello;
    use kira_runner_proto::mux::{Command, Config, HEADER, Header, Session};
    use kira_runner_proto::transport::{Link, ProcessLink, STDERR_CAP, Transport};
    use kira_runner_proto::{MAGIC, Service, client_handshake, relay};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::task::JoinHandle;
    use tokio::time::timeout;
    use tokio_util::sync::CancellationToken;

    const LIMIT: Duration = Duration::from_secs(30);

    async fn dial(link: &ProcessLink) -> (Link, JoinHandle<()>) {
        let dialed = link.dial(&CancellationToken::new()).await.unwrap();
        (dialed.link, tokio::spawn(dialed.driver))
    }

    async fn service(
        cancel: &CancellationToken,
        argv: &[&str],
        env: Env,
        dir: &Path,
        grace: Duration,
    ) -> Service {
        let (service, driver) = Service::start(cancel, words(argv), env, dir, None, grace)
            .await
            .unwrap();
        tokio::spawn(driver);
        service
    }

    fn words(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[tokio::test]
    async fn a_process_link_carries_bytes_caps_stderr_and_closes() {
        let kept = Arc::new(Mutex::new(0));
        let count = Arc::clone(&kept);
        let link = ProcessLink {
            argv: words(&["sh", "-c", "head -c 200000 /dev/zero >&2; cat"]),
            env: Vec::new(),
            tag: "docker:h1".into(),
            stderr: Some(Arc::new(move |bytes| *count.lock().unwrap() += bytes.len())),
        };
        assert_eq!(link.name(), "docker:h1");
        let (mut open, _driver) = dial(&link).await;
        open.write_all(b"ping").await.unwrap();
        let mut echoed = [0; 4];
        timeout(LIMIT, open.read_exact(&mut echoed))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&echoed, b"ping");
        timeout(LIMIT, open.close()).await.unwrap();
        assert_eq!(*kept.lock().unwrap(), STDERR_CAP);

        // Dropping a link ends its driver, which kills a process that would go on.
        let busy = ProcessLink {
            argv: words(&["sleep", "60"]),
            ..ProcessLink::default()
        };
        let (open, driver) = dial(&busy).await;
        drop(open);
        timeout(LIMIT, driver).await.unwrap().unwrap();

        let missing = ProcessLink {
            argv: words(&["/no/such/kira-runner"]),
            ..ProcessLink::default()
        };
        assert_eq!(missing.name(), "kira-runner");
        let failed = missing.dial(&CancellationToken::new()).await;
        assert_eq!(failed.err().unwrap().kind(), io::ErrorKind::NotFound);
    }

    /// A link to a shell that runs `before`, waits, then keeps all its input in `into`: what was
    /// sent is still in the pipe when the link's end begins.
    fn slow_reader(before: &str, into: &Path) -> ProcessLink {
        let script = format!("{before} sleep 0.3; cat > \"$0\"");
        let mut argv = words(&["sh", "-c", &script]);
        argv.push(into.into());
        ProcessLink {
            argv,
            ..ProcessLink::default()
        }
    }

    /// The data of the mux frames in `wire`.
    fn pushed(mut wire: &[u8]) -> Vec<u8> {
        let mut data = Vec::new();
        while let Some((head, rest)) = wire.split_first_chunk::<HEADER>() {
            let header = Header::decode(*head).unwrap();
            let length = match header.command {
                Command::Upd => 8,
                _ => usize::from(header.length),
            };
            if header.command == Command::Psh {
                data.extend_from_slice(&rest[..length]);
            }
            wire = &rest[length..];
        }
        data
    }

    #[tokio::test]
    async fn a_session_end_lets_the_process_read_all_that_was_sent() {
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("input");
        let (open, _driver) = dial(&slow_reader("", &kept)).await;
        let (session, driver) = Session::client(open, Config::default());
        let running = tokio::spawn(driver);
        let mut stream = session.open().unwrap();
        let data: Vec<u8> = (0..32 << 10).map(|at| at as u8).collect();
        timeout(LIMIT, stream.write_all(&data))
            .await
            .unwrap()
            .unwrap();
        timeout(LIMIT, stream.flush()).await.unwrap().unwrap();
        drop(session);
        timeout(LIMIT, running).await.unwrap().unwrap();
        assert_eq!(pushed(&std::fs::read(kept).unwrap()), data);
    }

    #[tokio::test]
    async fn a_failed_handshake_lets_the_process_read_the_hello() {
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("input");
        // A whole frame of an unknown type.
        let link = slow_reader("printf '\\001\\177';", &kept);
        let (open, _driver) = dial(&link).await;
        let hello = Hello {
            proto: 1,
            min_proto: 1,
            ..Hello::default()
        };
        let refused = timeout(LIMIT, client_handshake(open, hello)).await.unwrap();
        assert!(refused.is_err());
        assert!(std::fs::read(kept).unwrap().starts_with(MAGIC));
    }

    fn git_env() -> Env {
        let mut env = own_env();
        for (name, value) in [
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_AUTHOR_NAME", "t"),
            ("GIT_AUTHOR_EMAIL", "t@example.invalid"),
            ("GIT_COMMITTER_NAME", "t"),
            ("GIT_COMMITTER_EMAIL", "t@example.invalid"),
        ] {
            env.push((name.into(), value.into()));
        }
        env
    }

    async fn git(dir: &Path, args: &[&str]) -> String {
        let argv = [&["git"], args].concat();
        let cancel = CancellationToken::new();
        let mut service = service(&cancel, &argv, git_env(), dir, LIMIT).await;
        let mut out = String::new();
        timeout(LIMIT, service.read_to_string(&mut out))
            .await
            .unwrap()
            .unwrap();
        service.wait().await.unwrap();
        out
    }

    fn pkt(line: &str) -> String {
        format!("{:04x}{line}", line.len() + 4)
    }

    #[tokio::test]
    async fn a_relayed_upload_pack_answers_after_the_request_ended() {
        let repo = tempfile::tempdir().unwrap();
        git(repo.path(), &["init", "-q"]).await;
        git(repo.path(), &["commit", "-q", "--allow-empty", "-m", "one"]).await;
        let head = git(repo.path(), &["rev-parse", "HEAD"]).await;

        let cancel = CancellationToken::new();
        let argv = ["git", "upload-pack", "."];
        let mut service = service(&cancel, &argv, git_env(), repo.path(), LIMIT).await;
        let (mut client, mut near) = tokio::io::duplex(1 << 10);
        let relayed = async { relay(&mut near, &mut service, LIMIT, &cancel).await };
        let fetch = async {
            let want = pkt(&format!("want {}\n", head.trim()));
            let request = format!("{want}0000{}", pkt("done\n"));
            client.write_all(request.as_bytes()).await.unwrap();
            client.shutdown().await.unwrap();
            let mut answer = Vec::new();
            client.read_to_end(&mut answer).await.unwrap();
            answer
        };
        let (relayed, answer) = timeout(LIMIT, async { tokio::join!(relayed, fetch) })
            .await
            .unwrap();
        relayed.unwrap();
        assert!(answer.windows(4).any(|part| part == b"PACK"));
        service.wait().await.unwrap();
    }

    #[tokio::test]
    async fn cancel_ends_a_child_that_ignores_sigterm() {
        let cancel = CancellationToken::new();
        let argv = ["sh", "-c", "trap '' TERM; echo ready; sleep 60"];
        let grace = Duration::from_millis(200);
        let mut service = service(&cancel, &argv, own_env(), Path::new("."), grace).await;
        let mut ready = [0; 6];
        timeout(LIMIT, service.read_exact(&mut ready))
            .await
            .unwrap()
            .unwrap();
        cancel.cancel();
        let ended = timeout(Duration::from_secs(10), service.wait())
            .await
            .unwrap();
        assert_eq!(ended.unwrap_err().kind(), io::ErrorKind::Interrupted);
    }

    #[tokio::test]
    async fn a_grandchild_holding_stdout_delays_the_end_by_the_grace_only() {
        let argv = ["sh", "-c", "sleep 8 & echo hi"];
        let grace = Duration::from_millis(500);
        let cancel = CancellationToken::new();
        let start = Instant::now();
        let mut service = service(&cancel, &argv, own_env(), Path::new("."), grace).await;
        let mut out = Vec::new();
        timeout(LIMIT, service.read_to_end(&mut out))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(out, b"hi\n");
        assert!(start.elapsed() >= grace);
        assert!(start.elapsed() < Duration::from_secs(6));
        service.wait().await.unwrap();
    }
}
