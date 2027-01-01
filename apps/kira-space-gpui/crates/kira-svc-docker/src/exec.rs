//! A shell in a running container, with the terminal module's event shape.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bollard::container::LogOutput;
use bollard::exec::{ResizeExecOptions, StartExecOptions, StartExecResults};
use bollard::models::ExecConfig;
use bytes::Bytes;
use futures_util::{Stream, StreamExt as _};
use kira_messages::messages::catalog::backend::CORE_DOCKER_EDIT_TERMINAL_WINDOW_CLOSING_BODY;
use kira_service::{Batch, Ctx, ServiceError, codes};
use kira_wire::channels::DOCKER_EXEC;
use kira_wire::docker::{ExecOpenArgs, ExecOpenResult};
use kira_wire::terminal::Event;
use tokio::io::{AsyncWrite, AsyncWriteExt as _};
use tokio_util::sync::CancellationToken;

use crate::engine::{Client, Engine, EngineError, escape};
use crate::streams::Open;

const CALL_TIMEOUT: Duration = Duration::from_secs(15);
const BATCH_AFTER: Duration = Duration::from_millis(16);
const BATCH_BYTES: usize = 16 << 10;
const READ_BYTES: usize = 32 << 10;
const SHELL: &str = "if command -v bash >/dev/null 2>&1; then exec bash; else exec sh; fi";
const MAX_DIM: i64 = 1000;

type Output = Pin<Box<dyn Stream<Item = Result<LogOutput, bollard::errors::Error>> + Send>>;
type Input = Pin<Box<dyn AsyncWrite + Send>>;

/// How the shell ended.
#[derive(Default)]
struct End {
    exit_code: i64,
    error: String,
}

struct Session {
    exec: String,
    client: Arc<Client>,
    input: tokio::sync::Mutex<Input>,
}

pub struct Execs {
    ctx: Ctx,
    engine: Arc<Engine>,
    open: Arc<Open<Session>>,
}

fn size(cols: i64, rows: i64) -> Result<(u16, u16), ServiceError> {
    let dim = |value: i64| {
        (1..=MAX_DIM)
            .contains(&value)
            .then(|| u16::try_from(value).ok())?
    };
    dim(cols)
        .zip(dim(rows))
        .ok_or_else(|| ServiceError::contract("cols/rows must be within [1, 1000]"))
}

fn window_closing() -> ServiceError {
    ServiceError::text(
        codes::CONFLICT,
        CORE_DOCKER_EDIT_TERMINAL_WINDOW_CLOSING_BODY.text(),
    )
}

/// Creates the exec and attaches to it.
async fn dial(
    client: &Client,
    container: &str,
    (cols, rows): (u16, u16),
) -> Result<(String, Output, Input), EngineError> {
    // The library puts the id into the path as it is.
    escape(container, false)?;
    let config = ExecConfig {
        tty: Some(true),
        attach_stdin: Some(true),
        attach_stdout: Some(true),
        attach_stderr: Some(true),
        console_size: Some(vec![usize::from(rows), usize::from(cols)]),
        cmd: Some(["/bin/sh", "-c", SHELL].map(str::to_owned).into()),
        ..ExecConfig::default()
    };
    let docker = client.docker();
    let exec = docker.create_exec(container, config).await?.id;
    let options = StartExecOptions {
        detach: false,
        tty: true,
        output_capacity: Some(READ_BYTES),
    };
    match docker.start_exec(&exec, Some(options)).await? {
        StartExecResults::Attached { output, input } => Ok((exec, output, input)),
        StartExecResults::Detached => {
            let text = "the engine did not attach the shell";
            Err(ServiceError::new(codes::INTERNAL, text).into())
        }
    }
}

impl Execs {
    pub fn new(ctx: Ctx, engine: Arc<Engine>) -> Self {
        Self {
            ctx,
            engine,
            open: Arc::default(),
        }
    }

    /// The terminal id is held before the engine is asked, so that a window closing meanwhile
    /// ends the open.
    pub async fn open(&self, args: ExecOpenArgs) -> Result<ExecOpenResult, ServiceError> {
        if args.window_key.is_empty() || args.terminal_id.is_empty() || args.container_id.is_empty()
        {
            let text = "windowKey, terminalId and containerId are required";
            return Err(ServiceError::contract(text));
        }
        let size = size(args.cols, args.rows)?;
        let (_, token) = self.ctx.cancellable();
        let id = &args.terminal_id;
        if !self.open.reserve(id, &args.window_key, token.clone()) {
            return Err(ServiceError::contract("terminalId is already open"));
        }
        let dialed = tokio::select! {
            () = token.cancelled() => Err(window_closing()),
            dialed = self.attach(&args.container_id, size) => dialed,
        };
        let (session, output) = match dialed {
            Ok(dialed) => dialed,
            Err(error) => {
                self.open.finish(id, &token);
                return Err(error);
            }
        };
        let session = Arc::new(session);
        if !self.open.register(id, &token, session.clone()) {
            return Err(window_closing());
        }
        self.pump(token, args, session, output);
        Ok(ExecOpenResult {
            shell: "sh".to_owned(),
        })
    }

    async fn attach(
        &self,
        container: &str,
        size: (u16, u16),
    ) -> Result<(Session, Output), ServiceError> {
        let client = self.engine.for_call().await?;
        let dialed = tokio::time::timeout(CALL_TIMEOUT, dial(&client, container, size)).await;
        let (exec, output, input) = dialed
            .unwrap_or(Err(EngineError::Timeout))
            .map_err(|error| self.engine.failed(&client, error))?;
        // Older engines ignore the size given with the exec.
        let (width, height) = size;
        let resize = ResizeExecOptions { height, width };
        if let Err(error) = client.docker().resize_exec(&exec, resize).await {
            tracing::warn!(scope = "docker", %error, "first exec resize failed");
        }
        let session = Session {
            exec,
            client,
            input: tokio::sync::Mutex::new(input),
        };
        Ok((session, output))
    }

    fn pump(
        &self,
        token: CancellationToken,
        args: ExecOpenArgs,
        session: Arc<Session>,
        mut output: Output,
    ) {
        let events = self.ctx.events().clone();
        let (window, terminal_id) = (args.window_key, args.terminal_id.clone());
        let (batch, flushes) = Batch::new(
            BATCH_AFTER,
            BATCH_BYTES,
            Bytes::len,
            move |chunks: Vec<Bytes>, end: Option<End>| {
                let mut event = Event {
                    terminal_id: terminal_id.clone(),
                    data: STANDARD.encode(chunks.concat()),
                    exited: end.is_some(),
                    ..Event::default()
                };
                if let Some(end) = end {
                    event.exit_code = Some(end.exit_code);
                    event.error = end.error;
                }
                events.emit_to(&window, DOCKER_EXEC, event);
            },
        );
        self.ctx.spawn("docker exec batches", async move {
            flushes.await;
            Ok(())
        });
        let open = self.open.clone();
        let id = args.terminal_id;
        self.ctx.spawn("docker exec", async move {
            let read = async {
                while let Some(Ok(chunk)) = output.next().await {
                    batch.push(chunk.into_bytes());
                }
            };
            let closed = tokio::select! {
                () = token.cancelled() => true,
                () = read => false,
            };
            let end = if closed {
                End::default()
            } else {
                exit_of(&session).await
            };
            open.finish(&id, &token);
            batch.finish(end);
            Ok(())
        });
    }

    /// Writes nothing to a terminal that is not open.
    pub async fn write(&self, terminal_id: &str, data: &str) -> Result<(), ServiceError> {
        if terminal_id.is_empty() {
            return Err(ServiceError::required("terminalId"));
        }
        let data = STANDARD
            .decode(data)
            .map_err(|_| ServiceError::contract("data must be base64"))?;
        let Some(session) = self.open.get(terminal_id) else {
            return Ok(());
        };
        let mut input = session.input.lock().await;
        let written = async {
            input.write_all(&data).await?;
            input.flush().await
        };
        written
            .await
            .map_err(|error| ServiceError::new(codes::INTERNAL, error.to_string()))
    }

    pub async fn resize(
        &self,
        terminal_id: &str,
        cols: i64,
        rows: i64,
    ) -> Result<(), ServiceError> {
        if terminal_id.is_empty() {
            return Err(ServiceError::required("terminalId"));
        }
        let (width, height) = size(cols, rows)?;
        let Some(session) = self.open.get(terminal_id) else {
            return Ok(());
        };
        let resize = ResizeExecOptions { height, width };
        let asked = session.client.docker().resize_exec(&session.exec, resize);
        tokio::time::timeout(CALL_TIMEOUT, asked)
            .await
            .map_err(|_| EngineError::Timeout)
            .and_then(|done| done.map_err(EngineError::from))
            .map_err(|error| self.engine.failed(&session.client, error))
    }

    pub fn close(&self, terminal_id: &str) -> Result<(), ServiceError> {
        if terminal_id.is_empty() {
            return Err(ServiceError::required("terminalId"));
        }
        self.open.close(terminal_id, true);
        Ok(())
    }

    /// Ends the window's shells and the ones still being opened for it.
    pub fn close_window(&self, window: &str) {
        self.open.close_window(window);
    }

    /// For an engine switch and the stop: an exec still being opened is left to finish.
    pub fn end_all(&self) {
        self.open.end_all(true);
    }
}

async fn exit_of(session: &Session) -> End {
    let asked = session.client.docker().inspect_exec(&session.exec);
    let failed = |error: String| End {
        exit_code: 0,
        error,
    };
    match tokio::time::timeout(CALL_TIMEOUT, asked).await {
        Ok(Ok(found)) => End {
            exit_code: found.exit_code.unwrap_or_default(),
            error: String::new(),
        },
        Ok(Err(error)) => failed(EngineError::from(error).to_string()),
        Err(_) => failed(EngineError::Timeout.to_string()),
    }
}
