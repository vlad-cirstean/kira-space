//! Git over a runner link: one-off runs, routed ops and raw pack streams both ways.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_base::sync::lock;
use kira_process::own_env;
use kira_runner_proto::message::{self, Message, OpInfo, PackStream};
use kira_runner_proto::mux::Stream;
use kira_runner_proto::transport::Transport;
use kira_runner_proto::{Service, Stderr, relay, write_frame};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use crate::conn::{Conn, Options, drive, next_message};
use crate::error::Error;

/// Bounds the wait for `PackReady`.
const READY_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a relay waits for the other side to hang up after the git service ended.
pub(crate) const PACK_GRACE: Duration = Duration::from_secs(5);
/// What is kept of a service's stderr.
const STDERR_CAP: usize = 64 << 10;

/// What every git serving a runner link runs with: nothing waits for a person, and messages keep
/// one wording. The daemon on the host adds its own on top.
pub const LINK_GIT_ENV: [(&str, &str); 2] = [("GIT_TERMINAL_PROMPT", "0"), ("LC_ALL", "C")];

/// A raw pack protocol stream. Shutting it down half-closes it.
pub type PackConn = Stream;

impl Conn {
    /// Runs `git <spec.args>` on the runner's host and waits for its result. Dropping the future
    /// closes the stream, which the daemon does not take as a cancel: the run stops at its own
    /// time limit.
    pub async fn git_exec(&self, spec: message::GitExec) -> Result<message::GitResult, Error> {
        match self.round_trip(spec.into()).await? {
            Message::GitResult(result) => Ok(result),
            _ => Err(Error::Unexpected("git")),
        }
    }

    /// Asks the daemon for a routed op and passes each output line to `step` until the op ends. A
    /// queued op ends with `queued` set. Dropping the future leaves the op with the daemon.
    pub async fn routed_op(
        &self,
        op: message::RoutedOp,
        mut step: impl FnMut(&str),
    ) -> Result<message::OpDone, Error> {
        let mut stream = self.open_with(op.into()).await?;
        loop {
            match next_message(&mut stream).await? {
                Message::OpStep(line) => step(&line.line),
                Message::OpDone(done) => return Ok(done),
                _ => return Err(Error::Unexpected("op")),
            }
        }
    }

    /// The daemon's routed ops, oldest first.
    pub async fn op_status(&self) -> Result<Vec<OpInfo>, Error> {
        match self.round_trip(message::OpStatus::default().into()).await? {
            Message::OpList(list) => Ok(list.ops),
            _ => Err(Error::Unexpected("status")),
        }
    }

    /// Starts `service` on `repo`, a path on the runner's host. `protocol` is the caller's
    /// `GIT_PROTOCOL`, empty for version 0.
    pub async fn pack_stream(
        &self,
        service: &str,
        repo: &str,
        protocol: &str,
    ) -> Result<PackConn, Error> {
        let request = PackStream {
            service: service.to_owned(),
            repo: repo.to_owned(),
            protocol: protocol.to_owned(),
            ..PackStream::default()
        };
        self.ready_stream(request.into()).await
    }

    /// The counterpart of [`Conn::pack_stream`] for a process on the runner's host: the daemon
    /// opens a pack stream to the desktop for its repository `repo_id`.
    pub async fn bridge(
        &self,
        service: &str,
        repo_id: &str,
        protocol: &str,
    ) -> Result<PackConn, Error> {
        let request = message::BridgeOpen {
            service: service.to_owned(),
            repo: repo_id.to_owned(),
            protocol: protocol.to_owned(),
            ..message::BridgeOpen::default()
        };
        self.ready_stream(request.into()).await
    }

    /// The ready frame is read byte exact, so the bare stream holds every byte behind it.
    async fn ready_stream(&self, request: Message) -> Result<PackConn, Error> {
        let mut stream = self.open_with(request).await?;
        let reply = timeout(READY_TIMEOUT, next_message(&mut stream))
            .await
            .map_err(|_| Error::LinkLost)??;
        match reply {
            Message::PackReady(_) => Ok(stream),
            _ => Err(Error::Unexpected("pack")),
        }
    }
}

/// `kira-runner pack-bridge`, git's `ext::` helper on a runner host: asks the daemon for a pack
/// stream to the desktop and pipes `input` and `output` through it.
pub async fn run_pack_bridge<R, W>(
    cancel: &CancellationToken,
    transport: &dyn Transport,
    service: &str,
    repo_id: &str,
    protocol: &str,
    input: R,
    output: W,
) -> Result<(), Error>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let options = Options {
        kira_version: "pack-bridge".to_owned(),
        ..Options::default()
    };
    let (conn, driver) = Conn::dial(cancel, transport, options)
        .await
        .map_err(|error| Error::Refused(Arc::new(error)))?;
    drive(driver, async move {
        let mut pack = conn.bridge(service, repo_id, protocol).await?;
        let mut stdio = tokio::io::join(input, output);
        relay(&mut stdio, &mut pack, PACK_GRACE, cancel).await?;
        drop(pack);
        conn.close();
        Ok(())
    })
    .await
}

/// Answers a pack stream the runner opened to this desktop: runs `git upload-pack` on `repo_dir`,
/// which the caller mapped from the id in `request`, and relays until the exchange ends. Any
/// other service is refused before a process starts.
pub async fn serve_pack<S>(
    cancel: &CancellationToken,
    request: &PackStream,
    stream: &mut S,
    repo_dir: &Path,
) -> Result<(), Error>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // The host only fetches from the desktop: a receive-pack would let it write refs and objects
    // into the mirror.
    if request.service != message::SERVICE_UPLOAD_PACK {
        let why = format!("pack: service {:?} is not allowed", request.service);
        return Err(refuse(stream, message::CODE_BAD_REQUEST, why).await);
    }
    let mut env = own_env();
    env.extend(LINK_GIT_ENV.map(|(key, value)| (key.into(), value.into())));
    if !request.protocol.is_empty() {
        env.push(("GIT_PROTOCOL".into(), request.protocol.clone().into()));
    }
    let argv: Vec<OsString> = vec!["git".into(), "upload-pack".into(), repo_dir.into()];
    let said = Arc::new(Mutex::new(Vec::new()));
    let sink = said.clone();
    let stderr: Stderr = Box::new(move |bytes| {
        let mut said = lock(&sink);
        let take = bytes.len().min(STDERR_CAP - said.len());
        said.extend_from_slice(&bytes[..take]);
    });
    let started = Service::start(cancel, argv, env, Path::new("."), Some(stderr), PACK_GRACE).await;
    let (mut service, driver) = match started {
        Ok(started) => started,
        Err(error) => {
            return Err(refuse(stream, message::CODE_INTERNAL, error.to_string()).await);
        }
    };
    drive(driver, async move {
        let ready = write_frame(stream, &message::PackReady::default().into()).await;
        let relayed = match ready {
            Ok(()) => relay(stream, &mut service, PACK_GRACE, cancel)
                .await
                .map_err(Error::io),
            Err(error) => Err(Error::proto(error)),
        };
        service.close();
        if let Err(error) = service.wait().await {
            let said = String::from_utf8_lossy(&lock(&said)).trim().to_owned();
            let why = format!("{}: {error}: {said}", request.service);
            return Err(Error::io(std::io::Error::other(why)));
        }
        relayed
    })
    .await
}

/// Tells the peer why and gives the same as this side's error.
pub async fn refuse<S>(stream: &mut S, code: &str, why: String) -> Error
where
    S: AsyncWrite + Unpin + ?Sized,
{
    let error = message::Error {
        code: code.to_owned(),
        message: why,
        ..message::Error::default()
    };
    // The refusal is the error; a peer that is gone changes nothing.
    write_frame(stream, &error.clone().into()).await.ok();
    Error::Runner(error)
}
