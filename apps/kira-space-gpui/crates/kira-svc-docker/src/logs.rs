//! A container's logs, streamed to one window in batches of lines.

use std::sync::Arc;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use http_body_util::BodyExt as _;
use kira_service::{Batch, Ctx, ServiceError, codes};
use kira_wire::channels::DOCKER_LOGS;
use kira_wire::docker::{LogLine, LogsEvent, LogsOpenArgs};
use tokio_util::codec::{Decoder as _, LengthDelimitedCodec};
use tokio_util::sync::CancellationToken;

use crate::engine::{Client, Engine, EngineError, RawBody, escape};
use crate::frames::{Framer, Source};
use crate::raw::{self, Inspect};
use crate::streams::Open;

const OPEN_TIMEOUT: Duration = Duration::from_secs(15);
const BATCH_AFTER: Duration = Duration::from_millis(16);
const BATCH_LINES: usize = 500;
/// A frame of the engine's multiplexed stream: 8 bytes of header, then the payload.
const MAX_FRAME: usize = 16 << 20;
const HEADER: usize = 8;

type Lines = Batch<LogLine, String>;

/// One opened log body and how it is framed.
struct Body {
    body: RawBody,
    tty: bool,
}

pub struct Logs {
    ctx: Ctx,
    engine: Arc<Engine>,
    open: Arc<Open<()>>,
}

impl Logs {
    pub fn new(ctx: Ctx, engine: Arc<Engine>) -> Self {
        Self {
            ctx,
            engine,
            open: Arc::default(),
        }
    }

    /// An engine that refuses answers here; a later failure is the stream's last event.
    pub async fn open(&self, args: LogsOpenArgs) -> Result<(), ServiceError> {
        if args.window_key.is_empty() || args.stream_id.is_empty() || args.container_id.is_empty() {
            let text = "windowKey, streamId and containerId are required";
            return Err(ServiceError::contract(text));
        }
        if args.tail < -1 {
            return Err(ServiceError::contract(
                "tail must be -1 (all) or a line count",
            ));
        }
        let (ctx, token) = self.ctx.cancellable();
        let id = &args.stream_id;
        if !self.open.reserve(id, &args.window_key, token.clone())
            || !self.open.register(id, &token, Arc::new(()))
        {
            return Err(ServiceError::contract("streamId is already open"));
        }
        let opened = tokio::select! {
            () = token.cancelled() => Err(ServiceError::new(codes::INTERNAL, "context canceled")),
            opened = self.request(&args) => opened,
        };
        let source = match opened {
            Ok(source) => source,
            Err(error) => {
                self.open.finish(id, &token);
                return Err(error);
            }
        };
        self.pump(&ctx, token, args, source);
        Ok(())
    }

    async fn request(&self, args: &LogsOpenArgs) -> Result<Body, ServiceError> {
        let client = self.engine.for_call().await?;
        let asked = tokio::time::timeout(OPEN_TIMEOUT, request(&client, args)).await;
        asked
            .unwrap_or(Err(EngineError::Timeout))
            .map_err(|error| self.engine.failed(&client, error))
    }

    fn pump(&self, ctx: &Ctx, token: CancellationToken, args: LogsOpenArgs, source: Body) {
        let events = ctx.events().clone();
        let (window, stream_id) = (args.window_key, args.stream_id.clone());
        let (batch, flushes) = Batch::new(
            BATCH_AFTER,
            BATCH_LINES,
            |_: &LogLine| 1,
            move |lines, end: Option<String>| {
                let event = LogsEvent {
                    stream_id: stream_id.clone(),
                    lines,
                    ended: end.is_some(),
                    error: end.unwrap_or_default(),
                };
                events.emit_to(&window, DOCKER_LOGS, event);
            },
        );
        // Not under the stream's token: the last batch still goes out after a close.
        self.ctx.spawn("docker logs batches", async move {
            flushes.await;
            Ok(())
        });
        let open = self.open.clone();
        let (id, timestamps) = (args.stream_id, args.timestamps);
        self.ctx.spawn("docker logs", async move {
            let mut framer = Framer::new(timestamps);
            let failed = tokio::select! {
                () = token.cancelled() => None,
                read = read(source, &mut framer, &batch) => read.err(),
            };
            let mut rest = Vec::new();
            framer.flush(&mut rest);
            rest.into_iter().for_each(|line| batch.push(line));
            open.finish(&id, &token);
            batch.finish(failed.unwrap_or_default());
            Ok(())
        });
    }

    pub fn close(&self, stream_id: &str) {
        self.open.close(stream_id, false);
    }

    pub fn close_window(&self, window: &str) {
        self.open.close_window(window);
    }

    pub fn end_all(&self) {
        self.open.end_all(false);
    }
}

async fn request(client: &Client, args: &LogsOpenArgs) -> Result<Body, EngineError> {
    let id = escape(&args.container_id, false)?;
    let inspect: Inspect = raw::whole(client.get_json(&format!("/containers/{id}/json")).await?)?;
    let tail = match usize::try_from(args.tail) {
        Ok(tail) => tail.to_string(),
        Err(_) => "all".to_owned(),
    };
    let follow = u8::from(args.follow);
    let stamps = u8::from(args.timestamps);
    let path = format!(
        "/containers/{id}/logs?stdout=1&stderr=1&follow={follow}&tail={tail}&timestamps={stamps}"
    );
    Ok(Body {
        body: client.stream(&path).await?,
        tty: inspect.config.is_some_and(|config| config.tty),
    })
}

/// Reads the body into lines until it ends. The error is what the window is told.
async fn read(source: Body, framer: &mut Framer, batch: &Lines) -> Result<(), String> {
    let Body { mut body, tty } = source;
    let mut codec = LengthDelimitedCodec::builder()
        .length_field_offset(4)
        .length_field_length(4)
        // The frame keeps its header, whose length the field does not count.
        .length_adjustment(8)
        .num_skip(0)
        .max_frame_length(MAX_FRAME)
        .new_codec();
    let mut held = BytesMut::new();
    let mut lines = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|error| EngineError::transport(error).to_string())?;
        let Ok(data) = frame.into_data() else {
            continue;
        };
        if tty {
            framer.write(Source::Stdout, &data, &mut lines);
        } else {
            held.extend_from_slice(&data);
            while let Some(frame) = codec.decode(&mut held).map_err(|error| error.to_string())? {
                demux(&frame.freeze(), framer, &mut lines)?;
            }
        }
        lines.drain(..).for_each(|line| batch.push(line));
    }
    Ok(())
}

fn demux(frame: &Bytes, framer: &mut Framer, out: &mut Vec<LogLine>) -> Result<(), String> {
    let (Some(kind), Some(payload)) = (frame.first(), frame.get(HEADER..)) else {
        return Ok(());
    };
    match kind {
        2 => framer.write(Source::Stderr, payload, out),
        3 => {
            let text = String::from_utf8_lossy(payload);
            return Err(format!("error from daemon in stream: {text}"));
        }
        _ => framer.write(Source::Stdout, payload, out),
    }
    Ok(())
}
