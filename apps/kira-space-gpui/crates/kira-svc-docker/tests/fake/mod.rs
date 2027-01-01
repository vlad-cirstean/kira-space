//! A small HTTP/1.1 server that stands for an engine or a proxy and records what it was asked.

#![allow(dead_code, reason = "each test file uses a part")]
#![allow(clippy::unwrap_used, reason = "a test helper")]

use std::collections::BTreeMap;
use std::future::Future;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kira_svc_docker::engine::{CliContext, Client, Env, resolve};
use serde_json::Value;

#[derive(Clone, Debug)]
pub(crate) struct Seen {
    pub(crate) method: String,
    /// As written on the request line.
    pub(crate) target: String,
    pub(crate) body: Value,
}

impl Seen {
    /// `POST /containers/create?name=x`, without scheme, authority and version.
    pub(crate) fn call(&self) -> String {
        let path = self.target.split_once("/v1.").map_or_else(
            || self.target.clone(),
            |(_, rest)| {
                let at = rest.find('/').unwrap_or(0);
                rest[at..].to_owned()
            },
        );
        format!("{} {path}", self.method)
    }
}

pub(crate) type Answer = (u16, String);

pub(crate) struct Fake {
    pub(crate) port: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl Fake {
    /// `route` answers everything but `/version`.
    pub(crate) fn start(route: impl Fn(&Seen) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let (log, route) = (seen.clone(), Arc::new(route));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (log, route) = (log.clone(), route.clone());
                std::thread::spawn(move || serve(stream, &log, route.as_ref()));
            }
        });
        Self { port, seen }
    }

    pub(crate) fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    /// The calls after the version handshake.
    pub(crate) fn calls(&self) -> Vec<String> {
        let seen = self.seen();
        let calls = seen.iter().map(Seen::call);
        calls.filter(|call| !call.ends_with("/version")).collect()
    }
}

fn serve(stream: TcpStream, log: &Mutex<Vec<Seen>>, route: &dyn Fn(&Seen) -> Answer) {
    let mut out = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let mut words = line.split(' ');
        let method = words.next().unwrap_or_default().to_owned();
        let target = words.next().unwrap_or_default().to_owned();
        let mut length = 0;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 {
                return;
            }
            let Some((name, value)) = header.split_once(':') else {
                break;
            };
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let seen = Seen {
            method,
            target,
            body: serde_json::from_slice(&body).unwrap_or(Value::Null),
        };
        log.lock().unwrap().push(seen.clone());
        let (status, body) = if seen.target.ends_with("/version") {
            (200, r#"{"ApiVersion":"1.44"}"#.to_owned())
        } else {
            route(&seen)
        };
        let head = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        if out.write_all(head.as_bytes()).is_err() || out.write_all(body.as_bytes()).is_err() {
            return;
        }
    }
}

pub(crate) fn env(vars: &[(&str, String)]) -> Env {
    Env {
        vars: vars
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect::<BTreeMap<_, _>>(),
        home: PathBuf::from("/nonexistent"),
        default_socket: PathBuf::from("/nonexistent/docker.sock"),
        docker_places: Vec::new(),
    }
}

/// Runs `work` with a client connected as `env` says.
pub(crate) fn with_client<T, F>(env: Env, work: impl FnOnce(Client, Env) -> F + Send + 'static) -> T
where
    T: Send + 'static,
    F: Future<Output = T> + Send,
{
    let (_backend, ctx) = kira_service::testkit::start(Vec::new()).unwrap();
    let inner = ctx.clone();
    kira_service::testkit::wait(&ctx, async move {
        let resolved = resolve(&env, "", &CliContext::default()).await.unwrap();
        let client = Client::connect(&inner, &env, resolved).await.unwrap();
        work(client, env).await
    })
    .unwrap()
}
