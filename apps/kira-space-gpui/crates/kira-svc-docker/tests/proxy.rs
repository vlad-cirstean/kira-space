//! A proxied TCP engine is asked in absolute form, as a forward proxy needs.

mod fake;

use fake::{Fake, env, with_client};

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
}
