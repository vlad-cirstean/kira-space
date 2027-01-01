use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use kira_base::clock::deadline;
use kira_base::sync::unpoisoned;
use kira_files::{Perm, Service, WriteOptions};
use kira_process::run::Env;
use kira_process::shell::quote;
use kira_process::socket::Listener;
use subtle::ConstantTimeEq as _;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixStream;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use crate::prompt::{Answer, Prompter, Request, derive_masked, should_interpose};
use crate::wire::{self, Ask, Reply, var};

/// One credential wait: long enough for a passphrase, short enough that a broker fault never hangs
/// a remote operation.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
/// A connection outlives the wait, so a slow helper never races the close.
const GRACE: Duration = Duration::from_secs(5);
/// A request line beyond this is no askpass request.
const MAX_REQUEST: u64 = 1 << 20;

#[derive(Default)]
pub struct Options {
    /// `None` is [`DEFAULT_TIMEOUT`].
    pub timeout: Option<Duration>,
    /// The shim's fixed arguments before git's prompt; empty is this program and `askpass`.
    pub helper: Vec<OsString>,
}

#[derive(Clone)]
struct Entry {
    cancel: CancellationToken,
    prompter: Arc<dyn Prompter>,
}

/// The shim file, the private socket's secret and every running operation; one per process.
pub struct Broker {
    shim: PathBuf,
    socket: PathBuf,
    token: Zeroizing<String>,
    timeout: Duration,
    inherited_ask_pass: String,
    operations: Mutex<HashMap<String, Entry>>,
}

/// The accepting half of a [`Broker`]. Dropping it removes the socket and the shim.
pub struct Server {
    listener: Listener,
    broker: Arc<Broker>,
}

impl Broker {
    /// Writes the shim and binds the socket. The caller spawns [`Server::serve`].
    pub fn bind(options: Options) -> io::Result<(Arc<Self>, Server)> {
        let mut helper = options.helper;
        if helper.is_empty() {
            helper = vec![std::env::current_exe()?.into_os_string(), "askpass".into()];
        }
        let body = shim(&helper)?;
        // No other OS user can read the shim or reach the socket.
        let listener = Listener::bind("kira-askpass-", 32)?;
        let path = listener.dir().join("shim");
        let private = WriteOptions {
            mode: Some(0o700),
            perm: Perm::Static,
            ..WriteOptions::default()
        };
        Service::host()
            .write(&path, body.as_bytes(), &private)
            .map_err(|error| io::Error::other(format!("gitaskpass: write shim: {error}")))?;
        let broker = Arc::new(Self {
            shim: path,
            socket: listener.path().to_owned(),
            token: Zeroizing::new(listener.tokens().secret().to_owned()),
            timeout: options.timeout.unwrap_or(DEFAULT_TIMEOUT),
            inherited_ask_pass: std::env::var_os("GIT_ASKPASS")
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_default(),
            operations: Mutex::default(),
        });
        let server = Server {
            listener,
            broker: Arc::clone(&broker),
        };
        Ok((broker, server))
    }

    /// What every remote operation's git gets: the shim, the socket and the token.
    pub fn env(&self) -> Env {
        vec![
            var("GIT_ASKPASS", &self.shim),
            var("SSH_ASKPASS", &self.shim),
            var("SSH_ASKPASS_REQUIRE", "force"),
            var(wire::SOCKET, &self.socket),
            var(wire::TOKEN, self.token.as_str()),
        ]
    }

    /// [`should_interpose`] with this process's own `GIT_ASKPASS`.
    pub fn should_interpose(&self, core_ask_pass: &str) -> bool {
        should_interpose(core_ask_pass, &self.inherited_ask_pass)
    }

    /// Registers `prompter` until the answer is dropped; `cancel` ends every wait of it.
    pub fn operation(
        self: &Arc<Self>,
        cancel: CancellationToken,
        prompter: Arc<dyn Prompter>,
    ) -> io::Result<Operation> {
        let id = kira_base::random::hex(16).map_err(|error| io::Error::other(error.to_string()))?;
        self.operations()
            .insert(id.clone(), Entry { cancel, prompter });
        Ok(Operation {
            broker: Arc::clone(self),
            id,
        })
    }

    fn operations(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        unpoisoned(self.operations.lock())
    }

    /// `None` refuses: a bad request, token or operation, or no answer.
    async fn answer(&self, line: &[u8]) -> Option<Answer> {
        let ask: Ask = serde_json::from_slice(line).ok()?;
        if !bool::from(ask.token.as_bytes().ct_eq(self.token.as_bytes())) {
            return None;
        }
        let entry = self.operations().get(&ask.op_id).cloned()?;
        let request = Request {
            masked: !ask.confirm && derive_masked(&ask.prompt),
            confirm: ask.confirm,
            prompt: ask.prompt,
            ..Request::default()
        };
        tokio::select! {
            biased;
            () = entry.cancel.cancelled() => None,
            () = tokio::time::sleep_until(deadline(self.timeout)) => None,
            answer = entry.prompter.ask(request) => answer,
        }
    }

    async fn exchange(&self, stream: UnixStream) -> io::Result<()> {
        let (read, mut write) = stream.into_split();
        let mut line = Vec::new();
        BufReader::new(read.take(MAX_REQUEST))
            .read_until(b'\n', &mut line)
            .await?;
        if line.last() != Some(&b'\n') {
            return Ok(());
        }
        let answer = self.answer(&line).await;
        let reply = Reply {
            ok: answer.is_some(),
            answer: answer.as_ref().map_or("", |a| a.as_str()).into(),
        };
        // One allocation, large enough for every escape, so no copy of the answer is left behind.
        let mut out = Zeroizing::new(Vec::with_capacity(reply.answer.len() * 6 + 32));
        serde_json::to_writer(&mut *out, &reply)?;
        out.push(b'\n');
        write.write_all(&out).await
    }
}

impl Server {
    /// Accepts until `stop`, then ends every open connection and removes the socket's folder.
    pub async fn serve(self, stop: CancellationToken) -> io::Result<()> {
        let Self { listener, broker } = self;
        listener
            .serve(stop, |stream, stop| {
                let broker = Arc::clone(&broker);
                async move {
                    let ends = deadline(broker.timeout + GRACE);
                    tokio::select! {
                        () = stop.cancelled() => {}
                        // A helper that went away or overstayed gets nothing; it exits 1.
                        _ = tokio::time::timeout_at(ends, broker.exchange(stream)) => {}
                    }
                }
            })
            .await
    }
}

/// One remote operation's registration.
pub struct Operation {
    broker: Arc<Broker>,
    id: String,
}

impl Operation {
    /// Added to [`Broker::env`] for this operation's git.
    pub fn env(&self) -> Env {
        vec![
            var(wire::OP_ID, &self.id),
            var(
                wire::TIMEOUT_MS,
                self.broker.timeout.as_millis().to_string(),
            ),
        ]
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        self.broker.operations().remove(&self.id);
    }
}

/// One `exec` of `helper`, each argument quoted, then git's prompt.
fn shim(helper: &[OsString]) -> io::Result<String> {
    let mut body = String::from("#!/bin/sh\nexec");
    for arg in helper {
        let arg = arg.to_str().ok_or_else(|| {
            io::Error::other("gitaskpass: resolve executable: the path is not UTF-8")
        })?;
        body.push(' ');
        body.push_str(&quote(arg));
    }
    body.push_str(" \"$1\"\n");
    Ok(body)
}
