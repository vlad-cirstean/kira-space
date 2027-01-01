//! The MCP proxy: offline without a desktop, forwarding with one, on ports that outlive the daemon.

mod common;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod linked;
#[cfg(test)]
mod restart;

#[cfg(test)]
mod cases {
    use std::net::Ipv4Addr;
    use std::sync::Arc;
    use std::time::Duration;

    use bytes::Bytes;
    use http_body_util::{BodyExt as _, Full};
    use hyper::header::{AUTHORIZATION, CONNECTION, HOST};
    use hyper::{Request, StatusCode};
    use hyper_util::rt::TokioIo;
    use kira_runner_client::serve_mcp;
    use kira_runner_proto::message::{MCP_AGENT, Message};
    use kira_runner_testkit::client::{MemStore, client};
    use kira_runner_testkit::proc::Proc;
    use kira_runner_testkit::program::Kind;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::oneshot;

    use crate::common::{Running, run};
    use crate::harness::test;
    use crate::restart::{exit, until};

    /// `daemon.OfflineBody` of the runner.
    const OFFLINE_BODY: &str = r#"{"error":"Kira desktop offline"}"#;

    const CHUNK_LIMIT: Duration = Duration::from_secs(10);

    async fn post(port: i64, token: &str) -> (StatusCode, String) {
        let port = u16::try_from(port).expect("port");
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .expect("proxy");
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .expect("handshake");
        let request = Request::post("/mcp")
            .header(HOST, "127.0.0.1")
            .header(CONNECTION, "close")
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .body(Full::new(Bytes::from_static(b"{}")))
            .expect("request");
        let answered = async move {
            let response = sender.send_request(request).await.expect("response");
            let status = response.status();
            let body = response.into_body().collect().await.expect("body");
            (
                status,
                String::from_utf8_lossy(&body.to_bytes()).into_owned(),
            )
        };
        let (answer, ended) = tokio::join!(answered, connection);
        // The answer is in: how the connection ended after it says nothing.
        ended.ok();
        answer
    }

    /// The desktop's own MCP server: answers `agent <authorization>` to each request.
    async fn serve(listener: TcpListener) {
        loop {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n{}") {
                let read = stream.read_buf(&mut request).await.expect("request");
                assert_ne!(read, 0, "a cut request");
            }
            let request = String::from_utf8_lossy(&request);
            let authorization = request
                .lines()
                .filter_map(|line| line.split_once(": "))
                .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
                .map_or("", |(_, value)| value);
            let body = format!("agent {authorization}");
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .await
                .expect("response");
            stream.shutdown().await.ok();
        }
    }

    /// A client of the daemon; with `agent`, the desktop that proxies to that address. Its db
    /// server does not run.
    async fn linked_client(proc: &Proc, agent: Option<String>) -> Running {
        let store = Arc::new(MemStore::default());
        let client = run(client(Arc::new(proc.transport()), store, |config| {
            let Some(agent) = agent else { return };
            config.options.on_peer_stream = Some(Arc::new(move |first, mut stream, cancel| {
                let agent = agent.clone();
                Box::pin(async move {
                    let Message::McpDial(dial) = first else {
                        return;
                    };
                    let addr = (dial.which == MCP_AGENT).then_some(agent.as_str());
                    // A refused dial is the proxy's 503.
                    serve_mcp(&cancel, &mut stream, addr).await.ok();
                })
            }));
        }));
        client.wait().await.expect("link");
        client
    }

    /// Answers one request with a first chunk, then holds the response open until `rest` fires.
    async fn stream_in_two(listener: TcpListener, rest: oneshot::Receiver<()>) {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n{}") {
            let read = stream.read_buf(&mut request).await.expect("request");
            assert_ne!(read, 0, "a cut request");
        }
        let head = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nfirst\r\n";
        stream.write_all(head.as_bytes()).await.expect("head");
        rest.await.expect("the test");
        stream.write_all(b"0\r\n\r\n").await.expect("end");
        stream.shutdown().await.ok();
    }

    /// A server that answers a bit at a time reaches the agent a bit at a time.
    #[test]
    fn mcp_proxy_streams() {
        test(async || {
            let temp = tempfile::tempdir().expect("temp dir");
            let proc = Proc::new(temp.path(), Kind::Released)
                .await
                .expect("daemon");
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .expect("listen");
            let addr = listener.local_addr().expect("addr").to_string();
            let (release, rest) = oneshot::channel();
            let upstream = tokio::spawn(stream_in_two(listener, rest));
            let desk = linked_client(&proc, Some(addr)).await;
            let port = desk.mcp_env().await.expect("env").agent;
            let port = u16::try_from(port).expect("port");

            let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                .await
                .expect("proxy");
            let (mut sender, connection) =
                hyper::client::conn::http1::handshake(TokioIo::new(stream))
                    .await
                    .expect("handshake");
            let request = Request::post("/mcp")
                .header(HOST, "127.0.0.1")
                .body(Full::new(Bytes::from_static(b"{}")))
                .expect("request");
            let connection = tokio::spawn(connection);
            let response = sender.send_request(request).await.expect("response");
            let mut body = response.into_body();
            let first = tokio::time::timeout(CHUNK_LIMIT, body.frame())
                .await
                .expect("the first chunk while the response is open")
                .expect("a frame")
                .expect("body");
            assert_eq!(first.into_data().expect("data"), "first");
            release.send(()).expect("the upstream waits");
            assert!(body.frame().await.is_none(), "more than one chunk");
            drop((sender, body));
            connection.await.expect("connection").ok();
            upstream.await.expect("upstream");
            desk.close().await;
        });
    }

    #[test]
    fn mcp_proxy() {
        test(async || {
            let temp = tempfile::tempdir().expect("temp dir");
            let proc = Proc::new(temp.path(), Kind::Released)
                .await
                .expect("daemon");
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .expect("listen");
            let addr = listener.local_addr().expect("addr").to_string();
            let upstream = tokio::spawn(serve(listener));

            let setup = linked_client(&proc, None).await;
            let env = setup.mcp_env().await.expect("env");
            let ports = [env.agent, env.db, env.script];
            assert!(
                ports.iter().all(|&port| port != 0)
                    && env.agent != env.db
                    && env.script != env.db
                    && env.script != env.agent,
                "{ports:?}"
            );
            let (status, body) = post(env.agent, "t").await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
            assert_eq!(body, OFFLINE_BODY);

            let desk = linked_client(&proc, Some(addr)).await;
            until("the desktop link", async || {
                let (status, body) = post(env.agent, "tok").await;
                status == StatusCode::OK && body == "agent Bearer tok"
            })
            .await;
            let (status, _) = post(env.db, "tok").await;
            assert_eq!(
                status,
                StatusCode::SERVICE_UNAVAILABLE,
                "db with no listener"
            );

            // A new daemon on the same state binds the same ports.
            desk.close().await;
            setup.close().await;
            exit(&proc).await;
            let again = linked_client(&proc, None).await;
            let after = again.mcp_env().await.expect("env");
            assert_eq!((after.agent, after.db), (env.agent, env.db));
            again.close().await;
            upstream.abort();
            assert!(upstream.await.is_err_and(|error| error.is_cancelled()));
        });
    }
}
