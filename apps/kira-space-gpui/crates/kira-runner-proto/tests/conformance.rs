//! Every scenario runs twice: Rust as client and as server against the Go peer.

#[cfg(test)]
mod common;

#[cfg(test)]
mod cases {
    use bytes::BytesMut;
    use kira_runner_proto::message::Hello;
    use kira_runner_proto::transport::ByteStream;
    use kira_runner_proto::{CURRENT_PROTO, ServerInfo, client_handshake, server_handshake};
    use std::io;
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use std::time::{Duration, Instant};
    use tokio::io::{AsyncBufReadExt as _, BufReader};

    use super::common::link::*;
    use kira_runner_proto::mux::{Command, Config, Session, Stream, put};
    use sha2::{Digest, Sha256};
    use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
    use tokio::net::UnixStream;
    use tokio::time::timeout;

    /// The control stream: one line per command and per reply.
    struct Control {
        stream: Stream,
        pending: Vec<u8>,
    }

    impl Control {
        async fn new(side: &Session, client: bool) -> Self {
            Control {
                stream: control_stream(side, client).await,
                pending: Vec::new(),
            }
        }

        async fn send(&mut self, line: &str) {
            let line = format!("{line}\n");
            self.stream
                .write_all(line.as_bytes())
                .await
                .expect("control write");
        }

        async fn line(&mut self) -> String {
            loop {
                if let Some(end) = self.pending.iter().position(|&b| b == b'\n') {
                    let line = String::from_utf8_lossy(&self.pending[..end]).into_owned();
                    self.pending.drain(..=end);
                    return line;
                }
                let mut buf = [0u8; 4096];
                let n = self.stream.read(&mut buf).await.expect("control read");
                assert!(n > 0, "control stream ended");
                self.pending.extend_from_slice(&buf[..n]);
            }
        }

        async fn call(&mut self, command: &str) -> String {
            self.send(command).await;
            self.line().await
        }

        async fn ping(&mut self) -> Duration {
            let start = std::time::Instant::now();
            assert_eq!(self.call("ping").await, "pong");
            start.elapsed()
        }
    }

    /// Reads to end of stream and returns the length and checksum.
    async fn drain(stream: &mut Stream) -> io::Result<(usize, String)> {
        let mut buf = vec![0u8; 64 << 10];
        let mut hash = Sha256::new();
        let mut total = 0;
        loop {
            let n = stream.read(&mut buf).await?;
            if n == 0 {
                return Ok((total, hex(&hash.finalize())));
            }
            hash.update(&buf[..n]);
            total += n;
        }
    }

    /// Waits until the session reports closed.
    async fn ended(side: &Session) {
        while !side.is_closed() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    macro_rules! both_roles {
        ($name:ident, $limit:expr) => {
            mod $name {
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn client() {
                    tokio::time::timeout(
                        std::time::Duration::from_secs($limit),
                        super::$name(true),
                    )
                    .await
                    .expect("timed out");
                }
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn server() {
                    tokio::time::timeout(
                        std::time::Duration::from_secs($limit),
                        super::$name(false),
                    )
                    .await
                    .expect("timed out");
                }
            }
        };
    }

    both_roles!(many_streams, 90);
    async fn many_streams(client: bool) {
        let (side, _peer) = connect(client, &[]).await;
        let mut control = Control::new(&side, client).await;
        let echo = {
            let side = side.clone();
            tokio::spawn(async move {
                let mut tasks = Vec::new();
                for _ in 0..500 {
                    let mut s = side.accept().await.expect("accept");
                    tasks.push(tokio::spawn(async move {
                        let data = read_all(&mut s).await.expect("read");
                        s.write_all(&data).await.expect("echo");
                        s.shutdown().await.expect("close");
                        s
                    }));
                }
                // Streams stay alive until the Go side has compared every answer.
                let mut keep = Vec::new();
                for t in tasks {
                    keep.push(t.await.expect("echo task"));
                }
                keep
            })
        };
        control.send("open 500 2048").await;
        let mut ours = Vec::new();
        for i in 0..500u32 {
            let side = side.clone();
            ours.push(tokio::spawn(async move {
                let mut s = side.open().expect("open");
                let want: Vec<u8> = (0..2048u32).map(|j| (i + j) as u8).collect();
                s.write_all(b"echo\n").await.expect("header");
                s.write_all(&want).await.expect("write");
                s.shutdown().await.expect("close");
                assert_eq!(read_all(&mut s).await.expect("read"), want, "stream {i}");
            }));
        }
        for t in ours {
            t.await.expect("our stream");
        }
        assert_eq!(control.line().await, "open 500");
        let _keep = echo.await.expect("accept loop");
    }

    /// Enough to pass every window and buffer many times.
    const LARGE: usize = 64 << 20;

    both_roles!(large_up, 300);
    async fn large_up(client: bool) {
        let (side, _peer) = connect(client, &[]).await;
        let _control = Control::new(&side, client).await;
        let mut s = side.open().expect("open");
        s.write_all(b"sink\n").await.expect("header");
        let sum = send(&mut s, LARGE).await.expect("send");
        s.shutdown().await.expect("close");
        let reply = String::from_utf8(read_all(&mut s).await.expect("reply")).expect("text");
        assert_eq!(reply.trim(), format!("{LARGE} {sum}"));
    }

    both_roles!(large_down, 300);
    async fn large_down(client: bool) {
        let (side, _peer) = connect(client, &[]).await;
        let mut control = Control::new(&side, client).await;
        let mut s = side.open().expect("open");
        s.write_all(format!("source {LARGE}\n").as_bytes())
            .await
            .expect("header");
        let (n, sum) = drain(&mut s).await.expect("drain");
        assert_eq!(n, LARGE);
        assert_eq!(
            control.call(&format!("sum {}", s.id())).await,
            format!("sum {sum}")
        );
    }

    async fn worst_ping(control: &mut Control) -> Duration {
        let mut worst = Duration::ZERO;
        for _ in 0..20 {
            worst = worst.max(control.ping().await);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        worst
    }

    const FRAMES: usize = 10_000 + 8 * (32 << 10);

    both_roles!(slow_reader, 60);
    async fn slow_reader(client: bool) {
        let (side, _peer) = connect(client, &[]).await;
        let mut control = Control::new(&side, client).await;
        control.send("frames").await;
        assert_eq!(control.line().await, "ok");
        let mut unread = side.accept().await.expect("accept");
        tokio::time::sleep(Duration::from_millis(300)).await;
        let worst = worst_ping(&mut control).await;
        println!("slow reader on the Rust side: worst ping {worst:?}");
        assert!(worst < Duration::from_millis(100), "{worst:?}");

        // The other way: a Go stream nobody reads, and a writer blocked on its window.
        let mut stalled = side.open().expect("open");
        stalled.write_all(b"stall\n").await.expect("header");
        let writer = tokio::spawn(async move {
            stalled.write_all(&vec![0u8; 4 << 20]).await.ok();
        });
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            !writer.is_finished(),
            "writer passed the window of an unread stream"
        );
        let worst = worst_ping(&mut control).await;
        println!("slow reader on the Go side: worst ping {worst:?}");
        assert!(worst < Duration::from_millis(100), "{worst:?}");
        writer.abort();

        assert_eq!(drain(&mut unread).await.expect("drain").0, FRAMES);
    }

    both_roles!(half_close_ours, 60);
    async fn half_close_ours(client: bool) {
        let (side, _peer) = connect(client, &[]).await;
        let mut control = Control::new(&side, client).await;
        let mut s = side.open().expect("open");
        s.write_all(b"source 8388608\n").await.expect("header");
        s.shutdown().await.expect("close");
        let (n, sum) = drain(&mut s).await.expect("drain");
        assert_eq!(n, 8 << 20, "short answer after our half-close");
        assert_eq!(
            control.call(&format!("sum {}", s.id())).await,
            format!("sum {sum}")
        );
    }

    both_roles!(half_close_theirs, 60);
    async fn half_close_theirs(client: bool) {
        let (side, _peer) = connect(client, &[]).await;
        let mut control = Control::new(&side, client).await;
        control.send("ask").await;
        let mut s = side.accept().await.expect("accept");
        assert_eq!(read_all(&mut s).await.expect("question"), b"question");
        let sum = send(&mut s, 4 << 20)
            .await
            .expect("answer after their half-close");
        s.shutdown().await.expect("close");
        assert_eq!(control.line().await, format!("ask {} {sum}", 4 << 20));
    }

    both_roles!(silent_peer, 60);
    async fn silent_peer(client: bool) {
        let (ours, mut theirs) = UnixStream::pair().expect("pair");
        let sink = tokio::spawn(async move {
            let mut buf = [0u8; 4096];
            while theirs.read(&mut buf).await.is_ok_and(|n| n > 0) {}
        });
        let start = Instant::now();
        let side = side(ours, client);
        ended(&side).await;
        let took = start.elapsed();
        println!("silent peer detected after {took:?}");
        assert!(
            took >= Duration::from_secs(30) && took <= Duration::from_secs(40),
            "{took:?}"
        );
        sink.abort();
    }

    both_roles!(full_buffer_is_not_silence, 90);
    async fn full_buffer_is_not_silence(client: bool) {
        let (side, _peer) = connect(client, &[]).await;
        let mut control = Control::new(&side, client).await;
        assert_eq!(control.call("flood 40 262144").await, "ok");
        let mut streams = Vec::new();
        for _ in 0..40 {
            // Streams whose SYN arrived before the buffer filled; the rest wait their turn.
            match timeout(Duration::from_secs(2), side.accept()).await {
                Ok(s) => streams.push(s.expect("accept")),
                Err(_) => break,
            }
        }
        tokio::time::sleep(Duration::from_secs(45)).await;
        assert!(
            !side.is_closed(),
            "session ended while our receive buffer was full"
        );
        let got = streams.len();
        assert!(got > 0);
        let mut total = 0;
        let mut readers = Vec::new();
        for mut s in streams {
            readers.push(tokio::spawn(async move {
                (drain(&mut s).await.expect("drain").0, s)
            }));
        }
        for _ in got..40 {
            let mut s = side.accept().await.expect("late accept");
            readers.push(tokio::spawn(async move {
                (drain(&mut s).await.expect("drain").0, s)
            }));
        }
        for r in readers {
            total += r.await.expect("reader").0;
        }
        assert_eq!(total, 40 * 262_144);
        control.ping().await;
    }

    /// A download over a link that breaks. Returns what the reader saw.
    async fn broken_download(
        client: bool,
        fault: &str,
        after: usize,
    ) -> std::io::Result<(usize, String)> {
        let baseline = tokio::runtime::Handle::current()
            .metrics()
            .num_alive_tasks();
        let after = after.to_string();
        let (side, mut peer) = connect(client, &["-fault", fault, "-after", &after]).await;
        let result = {
            let download = async {
                let stream = if client {
                    side.open()
                } else {
                    side.accept().await
                };
                // The control stream only exists so that both sides have opened in the right order.
                let _control = stream?;
                let mut s = side.open()?;
                s.write_all(b"source 1048576\n").await?;
                drain(&mut s).await
            };
            timeout(Duration::from_secs(50), download)
                .await
                .expect("hang after a broken link")
        };
        peer.kill().await.ok();
        drop(side);
        tokio::time::sleep(Duration::from_millis(500)).await;
        let left = tokio::runtime::Handle::current()
            .metrics()
            .num_alive_tasks();
        assert!(left <= baseline, "{left} tasks left, {baseline} before");
        result
    }

    both_roles!(cut_and_truncated, 300);
    async fn cut_and_truncated(client: bool) {
        for fault in ["cut", "truncate"] {
            for after in [3, 100, 5000, 40_000, 70_003, 500_000] {
                let got = broken_download(client, fault, after).await;
                println!("{fault} after {after}: {:?}", got.as_ref().map(|(n, _)| n));
                assert!(
                    got.is_err(),
                    "{fault} after {after}: a broken link ended cleanly"
                );
            }
        }
    }

    both_roles!(flipped, 600);
    async fn flipped(client: bool) {
        let clean = broken_download(client, "flip", usize::MAX >> 1)
            .await
            .expect("no fault");
        for after in [0, 1, 2, 3, 8, 9, 10, 11, 16, 17, 40_000, 70_003] {
            let got = broken_download(client, "flip", after).await;
            // The protocol has no checksum: a flip in a payload, a stream id or a window value can
            // pass, on the Go side too. It must not hang, panic or leave a task.
            let seen = match &got {
                Ok(answer) if *answer == clean => "harmless".to_owned(),
                Ok((n, _)) => format!("{n} bytes, wrong content"),
                Err(e) => format!("error: {e}"),
            };
            println!("flip at {after}: {seen}");
            // The first four bytes are the first frame's version, command and length.
            assert!(after >= 4 || got.is_err(), "flip at {after} accepted");
        }
    }

    fn frame(version: u8, command: u8, length: u16, stream: u32) -> Vec<u8> {
        let mut f = vec![version, command];
        f.extend_from_slice(&length.to_le_bytes());
        f.extend_from_slice(&stream.to_le_bytes());
        f.extend(std::iter::repeat_n(0, length as usize));
        f
    }

    both_roles!(refused_frames, 60);
    async fn refused_frames(client: bool) {
        let bad = [
            ("SYN with length", frame(2, 0, 1, 8)),
            ("FIN with length", frame(2, 1, 1, 8)),
            ("NOP with length", frame(2, 3, 1, 0)),
            ("UPD of 4 bytes", frame(2, 4, 4, 8)),
            ("version 1", frame(1, 3, 0, 0)),
            ("unknown command", frame(2, 5, 0, 0)),
        ];
        for (name, bytes) in bad {
            let (ours, mut theirs) = UnixStream::pair().expect("pair");
            let side = side(ours, client);
            theirs.write_all(&bytes).await.expect("write");
            assert!(
                timeout(Duration::from_secs(2), ended(&side)).await.is_ok(),
                "{name} was accepted"
            );
            drop(theirs);
        }
    }

    /// A link whose every use panics, as a fault inside a session task would.
    struct Panics;

    impl ByteStream for Panics {}

    impl AsyncRead for Panics {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            panic!("the link panics")
        }
    }

    impl AsyncWrite for Panics {
        fn poll_write(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &[u8],
        ) -> Poll<io::Result<usize>> {
            Poll::Pending
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Pending
        }
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Pending
        }
    }

    #[tokio::test]
    async fn a_panic_in_a_session_task_closes_the_session() {
        let side = driven(Session::client(Panics, Config::default()));
        let waiting = timeout(Duration::from_secs(5), side.accept());
        assert!(waiting.await.expect("accept hung").is_err());
        assert!(side.is_closed());
    }

    #[tokio::test]
    async fn a_dropped_driver_closes_the_session() {
        let (ours, _theirs) = UnixStream::pair().expect("pair");
        let (session, driver) = Session::client(ours, Config::default());
        drop(driver);
        assert!(session.is_closed());
        assert!(session.open().is_err());
    }

    /// The peer has left: our writes fail while its answer is still unread.
    #[tokio::test]
    async fn a_failed_write_keeps_what_already_arrived() {
        // Enough frames that the reader yields to the writer long before it is through.
        const FRAMES: usize = 2000;
        let (ours, mut theirs) = tokio::io::duplex(4 << 20);
        let mut wire = BytesMut::new();
        put(&mut wire, Command::Syn, 2, &[]);
        for _ in 0..FRAMES {
            put(&mut wire, Command::Psh, 2, &[7; 1 << 10]);
        }
        put(&mut wire, Command::Fin, 2, &[]);
        theirs.write_all(&wire).await.expect("answer");
        drop(theirs);

        let (session, driver) = Session::client(ours, Config::default());
        // Its SYN is the write that fails.
        let _asked = session.open().expect("open");
        tokio::spawn(driver);
        let mut answer = session.accept().await.expect("accept");
        let mut got = Vec::new();
        timeout(Duration::from_secs(5), answer.read_to_end(&mut got))
            .await
            .expect("read hung")
            .expect("the whole answer");
        assert_eq!(got.len(), FRAMES << 10);
    }

    #[tokio::test]
    async fn a_dropped_session_ends_its_driver() {
        let (ours, _theirs) = UnixStream::pair().expect("pair");
        let (session, driver) = Session::client(ours, Config::default());
        let running = tokio::spawn(driver);
        drop(session);
        let ended = timeout(Duration::from_secs(5), running).await;
        ended.expect("driver hung").expect("driver");
    }

    async fn the_mux_follows_the_handshake(client: bool) {
        let (conn, mut child) = dial(client, &["-handshake"]).await;
        let conn = if client {
            let hello = Hello {
                proto: CURRENT_PROTO,
                min_proto: 1,
                ..Hello::default()
            };
            let (ack, conn) = client_handshake(conn, hello).await.unwrap();
            assert_eq!(ack.runner_version, "muxpeer");
            conn
        } else {
            let info = ServerInfo {
                proto: CURRENT_PROTO,
                runner_version: "test".into(),
                host: Default::default(),
            };
            let (hello, conn) = server_handshake(conn, &info).await.unwrap();
            assert_eq!(hello.kira_version, "muxpeer");
            conn
        };
        let session = side(conn, client);
        let mut control = BufReader::new(control_stream(&session, client).await);
        control.write_all(b"ping\n").await.unwrap();
        let mut answer = String::new();
        timeout(Duration::from_secs(30), control.read_line(&mut answer))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(answer, "pong\n");
        control.write_all(b"quit\n").await.unwrap();
        assert!(child.wait().await.unwrap().success());
    }

    #[tokio::test]
    async fn the_rust_desktop_reaches_a_go_runner() {
        the_mux_follows_the_handshake(true).await;
    }

    #[tokio::test]
    async fn a_go_desktop_reaches_the_rust_runner() {
        the_mux_follows_the_handshake(false).await;
    }
}
