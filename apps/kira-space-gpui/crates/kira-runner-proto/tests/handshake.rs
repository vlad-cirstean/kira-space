//! The handshake, and the multiplexer on the link it leaves behind.

#[cfg(test)]
mod cases {
    use std::io;
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use std::time::Duration;

    use kira_runner_proto::message::{Error, Hello, HelloAck, HostInfo, Message};
    use kira_runner_proto::mux::{Config, Session, accept_control, open_control};
    use kira_runner_proto::transport::ByteStream;
    use kira_runner_proto::{
        HANDSHAKE_TIMEOUT, HandshakeError, ServerInfo, client_handshake, read_frame,
        server_handshake, write_frame,
    };
    use proptest::prelude::*;
    use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, ReadBuf};
    use tokio::time::{Instant, sleep, timeout};

    fn info() -> ServerInfo {
        ServerInfo {
            proto: 1,
            runner_version: "0.3.32".into(),
            host: HostInfo {
                os: "linux".into(),
                arch: "amd64".into(),
                ..HostInfo::default()
            },
        }
    }

    fn hello(min_proto: u64, proto: u64) -> Hello {
        Hello {
            min_proto,
            proto,
            ..Hello::default()
        }
    }

    async fn pair(
        hello: Hello,
        info: ServerInfo,
    ) -> (
        Result<HelloAck, HandshakeError>,
        Result<Hello, HandshakeError>,
    ) {
        let (client, server) = tokio::io::duplex(1 << 10);
        // A side that fails drops its end, which ends the other.
        let (client, server) = tokio::join!(
            client_handshake(client, hello),
            server_handshake(server, &info)
        );
        (client.map(|(ack, _)| ack), server.map(|(hello, _)| hello))
    }

    /// The runner speaks one proto, the client a range.
    #[tokio::test]
    async fn negotiation() {
        // (client min, client max, runner, refused by the runner, refused by the client)
        for (min, max, runner, rejected, invalid) in [
            (1, 1, 1, false, false),
            (1, 2, 1, false, false),
            (2, 99, 1, true, false),
            (1, 1, 3, true, false),
            (2, 3, 1, true, false),
            (2, 1, 1, false, true),
            (0, 1, 1, false, true),
        ] {
            let name = format!("client {min}-{max}, runner {runner}");
            let info = ServerInfo {
                proto: runner,
                ..info()
            };
            let (client, server) = pair(hello(min, max), info).await;
            if invalid {
                assert!(matches!(client, Err(HandshakeError::BadHello(_))), "{name}");
            } else if rejected {
                for side in [client.map(drop), server.map(drop)] {
                    assert!(
                        matches!(side, Err(HandshakeError::Rejected { supported, .. })
                            if supported == [runner, runner]),
                        "{name}"
                    );
                }
            } else {
                let ack = client.unwrap();
                assert_eq!(ack.proto, runner, "{name}");
                assert_eq!(ack.host.os, "linux", "{name}");
                assert_eq!(ack.runner_version, "0.3.32", "{name}");
                assert_eq!(server.unwrap().proto, max, "{name}");
            }
        }
    }

    /// Reads `input`; what is written is kept.
    struct Script {
        input: io::Cursor<Vec<u8>>,
        written: Vec<u8>,
    }

    impl Script {
        fn new(input: &[u8]) -> Self {
            Self {
                input: io::Cursor::new(input.to_vec()),
                written: Vec::new(),
            }
        }
    }

    impl ByteStream for Script {}

    impl AsyncRead for Script {
        fn poll_read(
            mut self: Pin<&mut Self>,
            context: &mut Context<'_>,
            out: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Pin::new(&mut self.input).poll_read(context, out)
        }
    }

    impl AsyncWrite for Script {
        fn poll_write(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            data: &[u8],
        ) -> Poll<io::Result<usize>> {
            self.written.extend_from_slice(data);
            Poll::Ready(Ok(data.len()))
        }

        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }

        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test]
    async fn bad_magic_gets_no_answer() {
        let mut link = Script::new(b"GET / HTTP/1.1\r\n");
        let refused = server_handshake(&mut link, &info()).await.map(drop);
        assert!(matches!(refused, Err(HandshakeError::BadMagic)));
        assert!(link.written.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_stalled_peer_ends_the_handshake_and_the_link() {
        let (client, mut server) = tokio::io::duplex(1 << 10);
        let start = Instant::now();
        let refused = client_handshake(client, hello(1, 1)).await.map(drop);
        assert!(matches!(refused, Err(HandshakeError::Timeout)));
        assert_eq!(start.elapsed(), HANDSHAKE_TIMEOUT);

        // What the client sent is still there, then the end: the link is gone.
        let mut sent = Vec::new();
        server.read_to_end(&mut sent).await.unwrap();
        assert!(server.write_all(b"x").await.is_err());
    }

    /// A stream nobody reads stalls at its own window; the control stream keeps answering.
    #[tokio::test]
    async fn a_slow_stream_does_not_stall_the_control_stream() {
        let (client, server) = tokio::io::duplex(1 << 16);
        let info = info();
        let (client, server) = tokio::join!(
            client_handshake(client, hello(1, 1)),
            server_handshake(server, &info)
        );
        let (client, driver) = Session::client(client.unwrap().1, Config::default());
        tokio::spawn(driver);
        let (server, driver) = Session::server(server.unwrap().1, Config::default());
        tokio::spawn(driver);

        let mut control = open_control(&client).unwrap();
        let mut control_peer = accept_control(&server).await.unwrap();
        let mut bulk = client.open().unwrap();
        let _unread = server.accept().await.unwrap();
        let writer = tokio::spawn(async move {
            // Blocks at the stream's window.
            bulk.write_all(&vec![0; 4 << 20]).await.map(|()| 4 << 20)
        });
        sleep(Duration::from_millis(100)).await;

        let ping = Message::from(Error {
            code: "ping".into(),
            ..Error::default()
        });
        write_frame(&mut control, &ping).await.unwrap();
        let answer = timeout(Duration::from_secs(3), read_frame(&mut control_peer))
            .await
            .expect("control stream stalled behind the bulk stream");
        assert_eq!(answer.unwrap(), ping);
        assert!(!writer.is_finished(), "a write finished with no reader");

        client.close();
        assert!(writer.await.unwrap().is_err());
    }

    fn block_on<T>(work: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap()
            .block_on(work)
    }

    /// Any bytes, and any bytes behind the magic or a frame length.
    fn hostile() -> impl Strategy<Value = Vec<u8>> {
        let bytes = || proptest::collection::vec(any::<u8>(), 0..200);
        prop_oneof![
            bytes(),
            bytes().prop_map(|rest| [&b"KIRARUN1"[..], &rest].concat()),
            bytes().prop_map(|body| {
                let mut out = b"KIRARUN1".to_vec();
                out.push(body.len().min(127) as u8);
                out.extend(body);
                out
            }),
        ]
    }

    proptest! {
        #[test]
        fn no_bytes_break_a_frame_read(data in hostile()) {
            block_on(async {
                let mut rest = data.as_slice();
                while let Ok(message) = read_frame(&mut rest).await {
                    // What was accepted can be sent on and read as the same message.
                    let mut again = Vec::new();
                    write_frame(&mut again, &message).await.unwrap();
                    assert_eq!(read_frame(&mut again.as_slice()).await.unwrap(), message);
                }
            });
        }

        #[test]
        fn no_bytes_hang_or_break_a_handshake(data in hostile()) {
            block_on(async {
                if let Ok((hello, _)) = server_handshake(Script::new(&data), &info()).await {
                    assert!(hello.supports(info().proto));
                }
                client_handshake(Script::new(&data), hello(1, 1)).await.map(drop).ok();
            });
        }
    }
}
