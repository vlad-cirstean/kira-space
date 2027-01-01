//! The bytes the Go library sent for one script, recorded by `muxpeer`'s test, both roles.

#[cfg(test)]
mod cases {
    use bytes::BytesMut;
    use kira_runner_proto::mux::{Command, Config, HEADER, Header, Session, put, put_update};
    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
    use tokio::time::{Duration, timeout};

    const CLIENT: &[u8] = include_bytes!("../testdata/mux/client.bin");
    const SERVER: &[u8] = include_bytes!("../testdata/mux/server.bin");
    const NOP: &[u8] = include_bytes!("../testdata/mux/nop.bin");

    async fn sent(peer: &mut DuplexStream, out: &mut Vec<u8>, n: usize) {
        let mut buf = vec![0u8; n];
        timeout(Duration::from_secs(5), peer.read_exact(&mut buf))
            .await
            .expect("no more bytes")
            .expect("read");
        out.extend_from_slice(&buf);
    }

    async fn feed(peer: &mut DuplexStream, command: Command, stream: u32, payload: &[u8]) {
        let mut frame = BytesMut::new();
        put(&mut frame, command, stream, payload);
        peer.write_all(&frame).await.expect("feed");
    }

    async fn script(client: bool) -> Vec<u8> {
        let (ours, mut peer) = tokio::io::duplex(1 << 16);
        // A keepalive would interleave a NOP at a random point.
        let config = Config {
            keep_alive_interval: Duration::from_secs(3600),
            keep_alive_timeout: Duration::from_secs(7200),
            ..Config::default()
        };
        let (session, driver) = if client {
            Session::client(ours, config)
        } else {
            Session::server(ours, config)
        };
        tokio::spawn(driver);
        let theirs = if client { 2 } else { 3 };
        let mut out = Vec::new();
        let mut five = [0u8; 5];

        let mut s = session.open().expect("open");
        sent(&mut peer, &mut out, 8).await;
        s.write_all(b"hello").await.expect("write");
        sent(&mut peer, &mut out, 13).await;
        feed(&mut peer, Command::Psh, s.id(), b"world").await;
        s.read_exact(&mut five).await.expect("read");
        sent(&mut peer, &mut out, 16).await;
        let mut update = BytesMut::new();
        put_update(&mut update, s.id(), 5, 262_144);
        peer.write_all(&update).await.expect("feed");
        s.shutdown().await.expect("shutdown");
        sent(&mut peer, &mut out, 8).await;

        feed(&mut peer, Command::Syn, theirs, &[]).await;
        let mut accepted = session.accept().await.expect("accept");
        feed(&mut peer, Command::Psh, theirs, b"again").await;
        accepted.read_exact(&mut five).await.expect("read");
        sent(&mut peer, &mut out, 16).await;
        feed(&mut peer, Command::Fin, theirs, &[]).await;
        drop(accepted);
        sent(&mut peer, &mut out, 8).await;
        out
    }

    #[tokio::test]
    async fn same_bytes_as_go_as_client() {
        assert_eq!(script(true).await, CLIENT);
    }

    #[tokio::test]
    async fn same_bytes_as_go_as_server() {
        assert_eq!(script(false).await, SERVER);
    }

    #[tokio::test]
    async fn same_keepalive_frame_as_go() {
        let (ours, mut peer) = tokio::io::duplex(64);
        let config = Config {
            keep_alive_interval: Duration::from_millis(20),
            ..Config::default()
        };
        let (_session, driver) = Session::client(ours, config);
        tokio::spawn(driver);
        let mut out = Vec::new();
        sent(&mut peer, &mut out, HEADER).await;
        assert_eq!(out, NOP);
    }

    #[test]
    fn every_recorded_command_decodes() {
        let mut seen = Vec::new();
        for mut bytes in [CLIENT, SERVER, NOP] {
            while !bytes.is_empty() {
                let header =
                    Header::decode(bytes[..HEADER].try_into().expect("header")).expect("frame");
                seen.push(header.command);
                bytes = &bytes[HEADER + usize::from(header.length)..];
            }
        }
        for command in [
            Command::Syn,
            Command::Fin,
            Command::Psh,
            Command::Nop,
            Command::Upd,
        ] {
            assert!(seen.contains(&command), "{command:?} not recorded");
        }
    }
}
