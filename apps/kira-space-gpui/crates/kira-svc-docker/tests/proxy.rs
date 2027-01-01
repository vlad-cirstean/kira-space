//! A proxied TCP engine is asked in absolute form, as a forward proxy needs.

#[cfg(test)]
#[path = "fake/client.rs"]
mod client;
#[cfg(test)]
mod fake;

#[cfg(test)]
mod cases {
    use std::io::{Read as _, Write as _};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;

    use crate::client::with_client;
    use crate::fake::{Fake, env};
    use kira_svc_docker::engine::{CliContext, Client, resolve};

    fn engine() -> Fake {
        Fake::start(|_| (200, "[]".to_owned()))
    }

    #[test]
    fn a_proxy_is_asked_in_absolute_form() {
        let proxy = engine();
        let env = env(&[
            ("DOCKER_HOST", "tcp://engine.invalid:2375".to_owned()),
            ("HTTP_PROXY", format!("http://127.0.0.1:{}", proxy.port)),
        ]);
        with_client(env, |client, _| async move {
            client.get("/containers/json").await.unwrap();
        });
        let targets: Vec<String> = proxy.seen().into_iter().map(|seen| seen.target).collect();
        assert!(
            targets
                .iter()
                .any(|t| t == "http://engine.invalid:2375/v1.44/containers/json")
        );
        assert!(
            targets
                .iter()
                .all(|t| t.starts_with("http://engine.invalid:2375/"))
        );
    }

    #[test]
    fn a_loopback_engine_is_asked_directly() {
        let direct = engine();
        let proxy = engine();
        let env = env(&[
            ("DOCKER_HOST", format!("tcp://127.0.0.1:{}", direct.port)),
            ("HTTP_PROXY", format!("http://127.0.0.1:{}", proxy.port)),
        ]);
        with_client(env, |client, _| async move {
            client.get("/containers/json").await.unwrap();
        });
        assert!(proxy.seen().is_empty());
        assert!(
            direct
                .seen()
                .iter()
                .all(|seen| seen.target.starts_with('/'))
        );
        assert_eq!(direct.calls(), ["GET /containers/json"]);
        assert!(direct.seen().iter().all(|seen| seen.body.is_null()));
    }

    #[test]
    fn a_socks_proxy_carries_the_connection_to_the_engine() {
        let engine = engine();
        let (port, asked) = socks_to(engine.port);
        let env = env(&[
            ("DOCKER_HOST", "tcp://engine.invalid:2375".to_owned()),
            ("HTTP_PROXY", format!("socks5://me:secret@127.0.0.1:{port}")),
        ]);
        with_client(env, |client, _| async move {
            client.get("/containers/json").await.unwrap();
        });
        assert_eq!(asked.recv().unwrap(), ("engine.invalid".to_owned(), 2375));
        // Through SOCKS the requests are the engine's own, not absolute ones.
        assert!(
            engine
                .seen()
                .iter()
                .all(|seen| seen.target.starts_with('/'))
        );
    }

    #[test]
    fn an_https_proxy_is_spoken_to_in_tls() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (first, got) = mpsc::channel();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut byte = [0];
                stream.read_exact(&mut byte).ok();
                first.send(byte[0]).ok();
            }
        });
        let env = env(&[
            ("DOCKER_HOST", "tcp://engine.invalid:2375".to_owned()),
            ("HTTP_PROXY", format!("https://127.0.0.1:{port}")),
        ]);
        let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
        let inner = ctx.clone();
        let connected = kira_service::testkit::wait(&ctx, async move {
            let resolved = resolve(&env, "", &CliContext::default()).await.unwrap();
            Client::connect(&inner, &env, resolved).await.is_ok()
        })
        .unwrap();
        assert!(!connected);
        // The first byte of a TLS handshake record.
        assert_eq!(got.recv().unwrap(), 0x16);
    }

    /// A SOCKS5 proxy that asks for a password, sends every connection to `engine` and reports
    /// what it was asked for.
    fn socks_to(engine: u16) -> (u16, mpsc::Receiver<(String, u16)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (asked, got) = mpsc::channel();
        std::thread::spawn(move || {
            for mut client in listener.incoming().flatten() {
                let asked = asked.clone();
                std::thread::spawn(move || {
                    let target = handshake(&mut client);
                    asked.send(target).ok();
                    let mut upstream = TcpStream::connect(("127.0.0.1", engine)).unwrap();
                    let mut back = upstream.try_clone().unwrap();
                    let mut forth = client.try_clone().unwrap();
                    std::thread::spawn(move || std::io::copy(&mut back, &mut forth));
                    std::io::copy(&mut client, &mut upstream).ok();
                });
            }
        });
        (port, got)
    }

    fn take<const N: usize>(stream: &mut TcpStream) -> [u8; N] {
        let mut bytes = [0; N];
        stream.read_exact(&mut bytes).unwrap();
        bytes
    }

    fn text(stream: &mut TcpStream) -> String {
        let [length] = take(stream);
        let mut bytes = vec![0; usize::from(length)];
        stream.read_exact(&mut bytes).unwrap();
        String::from_utf8(bytes).unwrap()
    }

    fn handshake(stream: &mut TcpStream) -> (String, u16) {
        let [version, methods] = take(stream);
        assert_eq!(version, 5);
        let mut offered = vec![0; usize::from(methods)];
        stream.read_exact(&mut offered).unwrap();
        stream.write_all(&[5, 2]).unwrap();
        let [_] = take(stream);
        assert_eq!((text(stream), text(stream)), ("me".into(), "secret".into()));
        stream.write_all(&[1, 0]).unwrap();
        let [_, command, _, kind] = take(stream);
        assert_eq!((command, kind), (1, 3));
        let host = text(stream);
        let port = u16::from_be_bytes(take(stream));
        stream.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).unwrap();
        (host, port)
    }

    #[test]
    fn a_chosen_context_beats_the_variables_and_an_unknown_one_fails() {
        let env = env(&[("DOCKER_HOST", "tcp://127.0.0.1:1".to_owned())]);
        let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
        let (host, missing) = kira_service::testkit::wait(&ctx, async move {
            let cli = CliContext::default();
            let host = resolve(&env, "", &cli).await.unwrap().endpoint;
            let missing = resolve(&env, "gone", &cli).await.is_err();
            (host, missing)
        })
        .unwrap();
        assert_eq!(
            (host.source.as_str(), host.secure, host.remote),
            ("env", false, true)
        );
        assert!(missing);
    }
}
