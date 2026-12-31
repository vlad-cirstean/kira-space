//! An engine older than the types, and one that says things the types do not know.

mod common {
    pub mod tmp;
}

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use common::tmp::tmp;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use trial_docker::{Endpoint, Engine};

const CONTAINERS: &str = r#"[
 {"Id":"a","Names":["/a"],"State":"running","FutureField":{"x":1}},
 {"Id":"b","Names":["/b"],"State":"frozen"}
]"#;

/// Answers like an engine of API `api`: a newer version in the path is refused, as dockerd does.
fn serve(name: &str, api: &'static str) -> (PathBuf, Arc<Mutex<Vec<String>>>) {
    let path = tmp(name).join("d.sock");
    let listener = tokio::net::UnixListener::bind(&path).expect("bind");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut conn, _) = listener.accept().await.expect("accept");
            let log = log.clone();
            tokio::spawn(async move {
                let mut buf = vec![0; 8192];
                loop {
                    let n = conn.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let head = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let target = head.split_whitespace().nth(1).unwrap_or("").to_owned();
                    log.lock().expect("lock").push(target.clone());
                    let (versioned, route) = match target.strip_prefix("/v") {
                        Some(rest) => {
                            let (v, route) = rest.split_once('/').unwrap_or((rest, ""));
                            (Some(v.to_owned()), format!("/{route}"))
                        }
                        None => (None, target.clone()),
                    };
                    let minor =
                        |v: &str| v.split_once('.').and_then(|(_, m)| m.parse::<u32>().ok());
                    let (status, body) = if versioned.as_deref().and_then(minor) > minor(api) {
                        (
                            "400 Bad Request",
                            r#"{"message":"client version is too new"}"#.to_owned(),
                        )
                    } else if route.starts_with("/containers/json") {
                        ("200 OK", CONTAINERS.to_owned())
                    } else if route.starts_with("/system/df") {
                        // The shape engines before 1.52 answer with.
                        ("200 OK", r#"{"LayersSize":1,"Images":[],"Containers":[],"Volumes":[],"BuildCache":[]}"#.to_owned())
                    } else {
                        ("200 OK", format!(r#"{{"ApiVersion":"{api}"}}"#))
                    };
                    let reply = format!(
                        "HTTP/1.1 {status}\r\nApi-Version: {api}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    if conn.write_all(reply.as_bytes()).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    (path, seen)
}

#[tokio::test(flavor = "multi_thread")]
async fn older_engine() {
    let (path, seen) = serve("old", "1.44");
    let engine = Engine::connect(Endpoint::Unix(path))
        .await
        .expect("connect");
    assert_eq!(engine.version(), "1.44");
    engine.docker.version().await.expect("version");
    let seen = seen.lock().expect("lock").clone();
    println!("paths asked: {seen:?}");
    assert!(seen.iter().any(|p| p == "/version") && seen.iter().any(|p| p == "/v1.44/version"));

    // Disk usage before 1.52 has another shape; the typed model reads none of it.
    let usage = engine.docker.df(None).await.expect("df");
    println!("old-format disk usage decodes to: {usage:?}");
    assert!(usage.image_usage.is_none() && usage.volume_usage.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_values() {
    let (path, _) = serve("unknown", "1.44");
    let engine = Engine::connect(Endpoint::Unix(path))
        .await
        .expect("connect");
    // Unknown fields pass. An unknown enum value fails the whole list.
    let listed = engine.docker.list_containers(None).await;
    println!(
        "list with state \"frozen\": {:?}",
        listed.as_ref().map(Vec::len).map_err(ToString::to_string)
    );
    assert!(listed.is_err(), "library now tolerates unknown values");
    let (status, raw) = engine.raw_get("/containers/json").await.expect("raw");
    assert!(status == 200 && raw.len() == CONTAINERS.len());
}
