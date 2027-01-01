//! A link as the desktop and the runner build it: the handshake, then the multiplexer on the same
//! bytes, against the Go peer in the other role.

#[cfg(test)]
mod common;

#[cfg(test)]
mod cases {
    use std::time::Duration;

    use super::common::link::{control_stream, dial, side};
    use kira_runner_proto::message::Hello;
    use kira_runner_proto::{CURRENT_PROTO, ServerInfo, client_handshake, server_handshake};
    use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
    use tokio::time::timeout;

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
