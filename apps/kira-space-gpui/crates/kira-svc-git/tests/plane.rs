//! The graph data plane over a real backend, with a source that only counts.

mod support;

use std::sync::{Arc, Mutex, mpsc};

use kira_backend::message::StreamName;
use kira_service::{BoxFuture, Ctx, Registry, Service, ServiceError, codes, testkit};
use kira_svc_git::plane::{self, Chunks, GraphSource, MAX_FRAME};
use serde_json::{Value, json};

use support::{WAIT, Wire};

/// Serves `params`: `{"chunks": n}`, `{"fail": true}` or `{"hang": true}`. Each stream that is
/// over, however it ended, says so.
struct Counter {
    over: mpsc::Sender<()>,
}

struct Says(mpsc::Sender<()>);

impl Drop for Says {
    fn drop(&mut self) {
        self.0.send(()).ok();
    }
}

impl GraphSource for Counter {
    fn open(
        &self,
        ctx: Ctx,
        _: String,
        params: Value,
        chunks: Chunks,
    ) -> BoxFuture<'static, Result<(), ServiceError>> {
        let over = Says(self.over.clone());
        Box::pin(async move {
            let _over = over;
            if params["fail"] == true {
                return Err(ServiceError::new(codes::INTERNAL, "boom"));
            }
            if params["hang"] == true {
                ctx.cancelled().await;
            }
            for i in 0..params["chunks"].as_u64().unwrap_or(0) {
                chunks.send(json!({ "i": i }), &[1, 2, 3]).await?;
            }
            Ok(())
        })
    }
}

struct Serving {
    source: Arc<Counter>,
    max_frame: usize,
}

impl Service for Serving {
    fn name(&self) -> &'static str {
        "Plane"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.stream(
            StreamName::GitGraph,
            |service: Arc<Self>, ctx, stream| async move {
                plane::serve(ctx, stream, service.source.clone(), service.max_frame).await;
                Ok(())
            },
        );
    }
}

struct Rig {
    wire: Wire,
    over: Mutex<mpsc::Receiver<()>>,
}

impl Rig {
    fn new(max_frame: usize) -> Self {
        let (over, heard) = mpsc::channel();
        let serving = Serving {
            source: Arc::new(Counter { over }),
            max_frame,
        };
        let (backend, ctx) = testkit::start(vec![Arc::new(serving)]).unwrap();
        Self {
            wire: Wire::open(backend, ctx),
            over: Mutex::new(heard),
        }
    }

    fn stream_over(&self) {
        let heard = self.over.lock().unwrap().recv_timeout(WAIT);
        assert!(heard.is_ok(), "the stream still runs");
    }
}

fn open(id: i64, params: Value, credit: i64) -> Value {
    json!({ "t": "open", "id": id, "windowKey": "w", "params": params, "credit": credit })
}

#[test]
fn credit_gates_the_chunks() {
    let rig = Rig::new(MAX_FRAME);
    rig.wire.send(&open(1, json!({ "chunks": 3 }), 1));
    let (header, blob) = rig.wire.next();
    assert_eq!((&header["t"], &header["id"]), (&json!("chunk"), &json!(1)));
    assert_eq!(blob, [1, 2, 3]);
    rig.wire.quiet();

    rig.wire.send(&json!({ "t": "credit", "id": 1, "n": 2 }));
    assert_eq!(rig.wire.next().0["t"], "chunk");
    assert_eq!(rig.wire.next().0["t"], "chunk");
    let (end, _) = rig.wire.next();
    assert_eq!((&end["t"], &end["error"]), (&json!("end"), &Value::Null));
}

#[test]
fn cancel_ends_a_wait_for_credit_and_sends_no_end() {
    let rig = Rig::new(MAX_FRAME);
    rig.wire.send(&open(1, json!({ "chunks": 3 }), 1));
    rig.wire.next();
    rig.wire.send(&json!({ "t": "cancel", "id": 1 }));
    rig.stream_over();
    rig.wire.quiet();
}

#[test]
fn a_source_error_ends_the_stream_with_it() {
    let rig = Rig::new(MAX_FRAME);
    rig.wire.send(&open(4, json!({ "fail": true }), 0));
    let (end, _) = rig.wire.next();
    assert_eq!((&end["t"], &end["id"]), (&json!("end"), &json!(4)));
    assert_eq!(end["error"]["message"], "boom");
}

#[test]
fn a_chunk_over_the_limit_ends_the_stream() {
    let rig = Rig::new(8);
    rig.wire.send(&open(1, json!({ "chunks": 2 }), 2));
    let (end, _) = rig.wire.next();
    assert_eq!(end["error"]["code"], codes::FRAME_TOO_LARGE);
}

#[test]
fn a_second_open_of_a_live_id_keeps_the_first() {
    let rig = Rig::new(MAX_FRAME);
    rig.wire.send(&open(1, json!({ "chunks": 2 }), 1));
    rig.wire.next();
    rig.wire.send(&open(1, json!({ "chunks": 2 }), 1));
    let (end, _) = rig.wire.next();
    assert_eq!(end["t"], "end");
    assert!(end["error"].is_object());
    rig.wire.send(&json!({ "t": "credit", "id": 1, "n": 1 }));
    assert_eq!(rig.wire.next().0["t"], "chunk");
}

#[test]
fn closing_the_stream_cancels_what_runs() {
    let rig = Rig::new(MAX_FRAME);
    rig.wire.send(&open(1, json!({ "hang": true }), 0));
    rig.wire.quiet();
    let Rig { wire, over } = rig;
    let _backend = wire.close();
    assert!(over.lock().unwrap().recv_timeout(WAIT).is_ok());
}

#[test]
fn a_refused_frame_ends_its_stream_once() {
    let rig = Rig::new(MAX_FRAME);
    rig.wire.send(&open(1, json!({ "chunks": 3 }), 1));
    rig.wire.next();
    rig.wire
        .send(&json!({ "t": "credit", "id": 1, "n": 1, "extra": true }));
    let (end, _) = rig.wire.next();
    assert_eq!((&end["t"], &end["id"]), (&json!("end"), &json!(1)));
    assert_eq!(end["error"]["code"], codes::BAD_REQUEST);
    rig.stream_over();
    rig.wire.quiet();
}
