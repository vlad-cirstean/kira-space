//! Git services over a link: `upload-pack` and `receive-pack` on a host repository, and the bridge
//! that lets a process on the host reach a repository of the desktop.

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_process::Env;
use kira_runner_client::{drive, refuse};
use kira_runner_proto::message::{
    BridgeOpen, CODE_BAD_REQUEST, CODE_INTERNAL, CODE_UNAVAILABLE, GitExec, Message, PackReady,
    PackStream, SERVICE_RECEIVE_PACK, SERVICE_UPLOAD_PACK,
};
use kira_runner_proto::{Service, Stderr, read_frame, relay, write_frame};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;

use crate::config::ChildEnv;
use crate::desk::Desk;
use crate::git::{self, Bounded};

/// How long a client that never hangs up is waited for after the service ended.
const PACK_GRACE: Duration = Duration::from_secs(5);
/// The desktop's answer to a pack stream opened toward it.
const BRIDGE_READY: Duration = Duration::from_secs(30);
const MAX_STDERR: usize = 4 << 10;
const CHECK_MS: i64 = 10_000;
const MAX_PROTOCOL: usize = 64;

fn service_name(service: &str) -> Option<&'static str> {
    match service {
        SERVICE_UPLOAD_PACK => Some("upload-pack"),
        SERVICE_RECEIVE_PACK => Some("receive-pack"),
        _ => None,
    }
}

fn not_allowed(service: &str) -> String {
    format!("pack: service {service:?} is not allowed")
}

/// The user's environment (`receive-pack` runs the repository's hooks), then the host's.
fn pack_env(base: Env, protocol: &str) -> Result<Env, String> {
    let mut env = git::host_env(base);
    if !protocol.is_empty() {
        let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
        if protocol.len() > MAX_PROTOCOL
            || !protocol
                .bytes()
                .all(|byte| plain(byte) || byte == b'=' || byte == b':')
        {
            return Err("pack: bad protocol value".into());
        }
        env.push(("GIT_PROTOCOL".into(), protocol.into()));
    }
    Ok(env)
}

/// `repo` is a git directory or a worktree, by absolute path.
async fn check_repo(env: Env, repo: &str, stop: &CancellationToken) -> Result<(), String> {
    if !Path::new(repo).is_absolute() {
        return Err("pack: repo must be an absolute path".into());
    }
    let request = GitExec {
        dir: repo.to_owned(),
        args: vec!["rev-parse".into(), "--git-dir".into()],
        timeout_ms: CHECK_MS,
        ..GitExec::default()
    };
    let result = git::execute(env, &request, stop)
        .await
        .map_err(|why| format!("pack: {repo} is not a git directory: {why}"))?;
    if result.code != 0 {
        let said = String::from_utf8_lossy(&result.stderr);
        return Err(format!(
            "pack: {repo} is not a git repository: {}",
            said.trim()
        ));
    }
    Ok(())
}

/// Answers a `PackStream`: runs the service on the stream's bytes. After `PackReady` the stream
/// is raw.
pub async fn serve<S>(
    stream: &mut S,
    request: &PackStream,
    env: &ChildEnv,
    stop: &CancellationToken,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Some(name) = service_name(&request.service) else {
        drop(refuse(stream, CODE_BAD_REQUEST, not_allowed(&request.service)).await);
        return;
    };
    let base = env.get().await;
    let checked = async {
        let service_env = pack_env(base.clone(), &request.protocol)?;
        check_repo(base, &request.repo, stop).await?;
        Ok::<_, String>(service_env)
    };
    let service_env = match checked.await {
        Ok(service_env) => service_env,
        Err(why) => {
            drop(refuse(stream, CODE_BAD_REQUEST, why).await);
            return;
        }
    };
    // Read only to keep the pipe moving: git's words can carry an address with a password.
    let said = Arc::new(Mutex::new(Bounded::new(MAX_STDERR)));
    let sink = Arc::clone(&said);
    let stderr: Stderr = Box::new(move |bytes| lock(&sink).push(bytes));
    let argv = ["git", name, request.repo.as_str()]
        .map(Into::into)
        .to_vec();
    let here = Path::new(".");
    let started = Service::start(stop, argv, service_env, here, Some(stderr), git::GRACE).await;
    let (mut service, driver) = match started {
        Ok(started) => started,
        Err(error) => {
            drop(refuse(stream, CODE_INTERNAL, error.to_string()).await);
            return;
        }
    };
    drive(driver, async move {
        let ready = write_frame(stream, &PackReady::default().into()).await;
        let relayed = match ready {
            Ok(()) => relay(stream, &mut service, PACK_GRACE, stop).await,
            Err(error) => Err(io::Error::other(error)),
        };
        service.close();
        let waited = service.wait().await;
        if relayed.is_err() || waited.is_err() {
            tracing::info!(
                service = name,
                exit = ?waited.map_err(|error| error.to_string()),
                relay = ?relayed.map_err(|error| error.kind()),
                "pack stream ended"
            );
        }
    })
    .await;
}

/// Answers a `BridgeOpen` from a process on this host: opens a pack stream to the desktop and
/// relays bytes.
pub async fn bridge<S>(stream: &mut S, request: &BridgeOpen, desk: &Desk, stop: &CancellationToken)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let offline = || "desktop offline".to_owned();
    if !desk.is_serving() {
        drop(refuse(stream, CODE_UNAVAILABLE, offline()).await);
        return;
    }
    if service_name(&request.service).is_none() {
        drop(refuse(stream, CODE_BAD_REQUEST, not_allowed(&request.service)).await);
        return;
    }
    let Ok(mut desktop) = desk.open() else {
        drop(refuse(stream, CODE_UNAVAILABLE, offline()).await);
        return;
    };
    let ask = PackStream {
        service: request.service.clone(),
        repo: request.repo.clone(),
        protocol: request.protocol.clone(),
        ..PackStream::default()
    };
    let answered = async {
        write_frame(&mut desktop, &ask.into()).await?;
        read_frame(&mut desktop).await
    };
    let reply = tokio::select! {
        () = stop.cancelled() => return,
        reply = tokio::time::timeout(BRIDGE_READY, answered) => reply,
    };
    let reply = match reply {
        Ok(Ok(reply)) => reply,
        Ok(Err(error)) => {
            let why = format!("desktop did not answer: {error}");
            drop(refuse(stream, CODE_UNAVAILABLE, why).await);
            return;
        }
        Err(_) => {
            let why = "desktop did not answer in time".to_owned();
            drop(refuse(stream, CODE_UNAVAILABLE, why).await);
            return;
        }
    };
    match reply {
        Message::Error(error) => drop(write_frame(stream, &error.into()).await),
        Message::PackReady(_) => {
            if write_frame(stream, &PackReady::default().into())
                .await
                .is_ok()
                && let Err(error) = relay(stream, &mut desktop, PACK_GRACE, stop).await
            {
                tracing::debug!(error = %error.kind(), "bridge ended");
            }
        }
        _ => {
            let why = "desktop sent an unexpected answer".to_owned();
            drop(refuse(stream, CODE_INTERNAL, why).await);
        }
    }
}
