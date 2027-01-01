//! A desktop process the suite starts: one to kill, or git's `ext::` helper. Never linked into
//! the app.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use kira_base::sync::lock;
use kira_runner_client::{BoxError, Conn, Handler, Options, SeqStore, drive};
use kira_runner_proto::message::Record;
use kira_runner_proto::relay;
use kira_runner_proto::transport::Transport;
use kira_runner_testkit::client::{client, unix};
use kira_runner_testkit::link::{Fault, FaultyTransport, Plan};
use tokio::net::unix::pipe;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// How long the session has to end.
const SESSION_LIMIT: Duration = Duration::from_secs(60);
/// Cuts the pack client's link after that many bytes read from the daemon.
const CUT_ENV: &str = "KIRA_PACKTEST_CUT";
/// How long git has to hang up after the service ended. A cut exchange always takes this long: git
/// waits for this process to end while this process waits for git.
const PACK_GRACE: Duration = Duration::from_secs(1);

#[tokio::main]
async fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    let run = match mode.as_ref().and_then(|mode| mode.to_str()) {
        Some("helper-client") => helper_client(args.collect()).await,
        Some("pack-client") => pack_client(args.collect()).await,
        _ => Err(io::Error::other(
            "usage: runner-suite-helper helper-client|pack-client",
        )),
    };
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Not through `eprintln!`: a closed stderr must not turn the status into a panic.
            writeln!(io::stderr(), "runner-suite-helper: {error}").ok();
            ExitCode::FAILURE
        }
    }
}

/// The value of `--name <value>`.
fn flag(args: &[OsString], name: &str) -> io::Result<OsString> {
    args.as_chunks::<2>()
        .0
        .iter()
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
        .ok_or_else(|| io::Error::other(format!("missing {name}")))
}

/// Applied seqs in a file, so the next process resumes where this one was killed.
struct FileStore {
    path: PathBuf,
    held: Mutex<HashMap<String, u64>>,
}

impl FileStore {
    fn open(path: PathBuf) -> io::Result<Self> {
        let held = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => HashMap::new(),
            Err(error) => return Err(error),
        };
        Ok(Self {
            path,
            held: Mutex::new(held),
        })
    }

    /// A rename over the file, so a kill leaves the old map or the new one.
    fn save(&self, session: &str, seq: u64) -> io::Result<()> {
        let mut held = lock(&self.held);
        let last = held.entry(session.to_owned()).or_default();
        *last = seq.max(*last);
        let mut temp = self.path.clone().into_os_string();
        temp.push(".tmp");
        std::fs::write(&temp, serde_json::to_vec(&*held)?)?;
        std::fs::rename(temp, &self.path)
    }
}

impl SeqStore for FileStore {
    fn last_seq<'a>(&'a self, session: &'a str) -> BoxFuture<'a, Result<u64, BoxError>> {
        let last = lock(&self.held).get(session).copied().unwrap_or_default();
        Box::pin(std::future::ready(Ok(last)))
    }

    fn set_last_seq<'a>(
        &'a self,
        session: &'a str,
        seq: u64,
    ) -> BoxFuture<'a, Result<(), BoxError>> {
        let saved = self.save(session, seq).map_err(BoxError::from);
        Box::pin(std::future::ready(saved))
    }
}

/// One line per applied seq.
struct Applied(Mutex<File>);

impl Handler for Applied {
    fn apply<'a>(&'a self, record: &'a Record) -> BoxFuture<'a, Result<(), BoxError>> {
        let line = format!("{}\n", record.seq);
        let written = lock(&self.0)
            .write_all(line.as_bytes())
            .map_err(BoxError::from);
        Box::pin(std::future::ready(written))
    }
}

/// `helper-client --state <dir> --store <file> --applied <file> --session <id>`: attaches the
/// session from its stored seq and ends once the session did.
async fn helper_client(args: Vec<OsString>) -> io::Result<()> {
    let state = flag(&args, "--state")?;
    let store = FileStore::open(flag(&args, "--store")?.into())?;
    let applied = OpenOptions::new()
        .append(true)
        .create(true)
        .open(flag(&args, "--applied")?)?;
    let session = flag(&args, "--session")?
        .into_string()
        .map_err(|_| io::Error::other("--session is not text"))?;
    let (client, driver) = client(
        Arc::new(unix(Path::new(&state))),
        Arc::new(store),
        |config| {
            config.options.kira_version = "helper".to_owned();
        },
    );
    drive(driver, async move {
        let ended = async {
            let open = client
                .open(&session, Arc::new(Applied(Mutex::new(applied))))
                .await
                .map_err(io::Error::other)?;
            timeout(SESSION_LIMIT, open.done())
                .await
                .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?;
            open.error()
                .map_or(Ok(()), |error| Err(io::Error::other(error)))
        }
        .await;
        client.close().await;
        ended
    })
    .await
}

/// `pack-client <state> <service> <repo>`: a desktop-side bridge, which pipes stdin and stdout
/// through a pack stream to the daemon's repository.
async fn pack_client(args: Vec<OsString>) -> io::Result<()> {
    let [state, service, repo] = args.as_slice() else {
        return Err(io::Error::other(
            "usage: pack-client <state> <service> <repo>",
        ));
    };
    let text = |value: &OsString| {
        value
            .clone()
            .into_string()
            .map_err(|_| io::Error::other("not text"))
    };
    let (service, repo) = (text(service)?, text(repo)?);
    let socket = unix(Path::new(state));
    let transport: Box<dyn Transport> = match std::env::var(CUT_ENV).ok() {
        None => Box::new(socket),
        Some(cut) => {
            let after = cut.parse().map_err(io::Error::other)?;
            Box::new(FaultyTransport::new(socket, 1, move |_| Plan {
                fault: Fault::Cut,
                after,
                ..Plan::default()
            }))
        }
    };
    let cancel = CancellationToken::new();
    let options = Options {
        kira_version: "pack-client".to_owned(),
        ..Options::default()
    };
    let (conn, driver) = Conn::dial(&cancel, transport.as_ref(), options)
        .await
        .map_err(io::Error::other)?;
    // Pipes, not `tokio::io::stdin`: a read left on a blocking thread would hold the exit of a
    // cut client until git hung up.
    let owned =
        |fd: std::os::fd::BorrowedFd<'_>| -> io::Result<OwnedFd> { fd.try_clone_to_owned() };
    let input = pipe::Receiver::from_owned_fd(owned(io::stdin().as_fd())?)?;
    let output = pipe::Sender::from_owned_fd(owned(io::stdout().as_fd())?)?;
    let protocol = std::env::var("GIT_PROTOCOL").unwrap_or_default();
    drive(driver, async move {
        let piped = async {
            let mut pack = conn
                .pack_stream(&service, &repo, &protocol)
                .await
                .map_err(io::Error::other)?;
            let mut stdio = tokio::io::join(input, output);
            relay(&mut stdio, &mut pack, PACK_GRACE, &cancel).await
        }
        .await;
        conn.close();
        piped
    })
    .await
}
