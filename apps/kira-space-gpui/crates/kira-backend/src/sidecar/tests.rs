//! The protocol against a backend played over pipes, and against real child processes.

use std::io::{PipeReader, PipeWriter, pipe};

use serde_json::json;

use super::*;
use crate::fake::FakeHost;
use crate::frame::{Frame, MAX_CHUNK};
use crate::host::HostResult;
use crate::pump::block_on;

pub(super) struct NoProcess;

impl Process for NoProcess {
    fn try_exit(&mut self) -> Option<String> {
        Some("test".into())
    }

    fn kill(&mut self) {}
}

pub(super) fn within<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(run()));
    rx.recv_timeout(Duration::from_secs(10)).expect("timed out")
}

/// The Go side of the pipes.
struct Peer {
    from: Inbound<PipeReader>,
    to: PipeWriter,
}

impl Peer {
    fn read(&mut self) -> (Lane, u64, Control) {
        let (lane, id, payload) = self.from.next().unwrap().expect("input ended");
        (lane, id, serde_json::from_slice(&payload).unwrap())
    }

    fn frame(&mut self, lane: Lane, id: u64, more: bool, payload: &[u8]) {
        let mut bytes = Vec::new();
        Frame {
            lane,
            more,
            id,
            payload: payload.to_vec(),
        }
        .encode(&mut bytes)
        .unwrap();
        self.to.write_all(&bytes).unwrap();
    }

    fn send(&mut self, lane: Lane, id: u64, message: serde_json::Value) {
        self.frame(lane, id, false, &serde_json::to_vec(&message).unwrap());
    }
}

fn pair(schema: &str, host: Option<Arc<dyn HostCalls>>) -> (Result<Sidecar, StartError>, Peer) {
    let (app_in, peer_out) = pipe().unwrap();
    let (peer_in, app_out) = pipe().unwrap();
    let mut peer = Peer {
        from: Inbound::new(peer_in),
        to: peer_out,
    };
    peer.send(
        Lane::Control,
        0,
        json!({ "t": "hello", "protocol": PROTOCOL, "schema": schema, "app": "go" }),
    );
    let mut options = StartOptions::new("unused", "0.0.0");
    options.host = host;
    let sidecar = connect(app_in, app_out, io::empty(), Box::new(NoProcess), options);
    (sidecar, peer)
}

fn connected(host: Option<Arc<dyn HostCalls>>) -> (Arc<dyn Backend>, Peer) {
    let (sidecar, mut peer) = pair(SCHEMA_HASH, host);
    let (_, _, hello) = peer.read();
    assert!(matches!(
        hello,
        Control::Hello {
            protocol: PROTOCOL,
            ..
        }
    ));
    (Arc::new(sidecar.unwrap()), peer)
}

#[test]
fn another_schema_is_refused() {
    let (sidecar, _peer) = pair("other", None);
    assert!(matches!(
        sidecar.err(),
        Some(StartError::Mismatch { schema, .. }) if schema == "other"
    ));
}

#[test]
fn a_dropped_call_cancels_and_its_late_result_is_ignored() {
    let (backend, mut peer) = connected(None);
    let dropped = backend.call_raw("A.B", json!([]));
    let (_, id, call) = peer.read();
    assert!(matches!(call, Control::Call { .. }));
    drop(dropped);
    assert_eq!(peer.read(), (Lane::Control, id, Control::Cancel));
    peer.send(Lane::Control, id, json!({ "t": "result", "value": 1 }));

    let next = backend.call_raw("A.B", json!([]));
    let (_, id, _) = peer.read();
    peer.send(Lane::Control, id, json!({ "t": "result", "value": 2 }));
    assert_eq!(within(move || next.wait_blocking()), Ok(json!(2)));
}

#[test]
fn interleaved_chunks_reach_their_calls_and_events_come_before_the_result() {
    let (backend, mut peer) = connected(None);
    let events = backend.events();
    let first = backend.call_raw("A.First", json!([]));
    let second = backend.call_raw("A.Second", json!(["x".repeat(MAX_CHUNK)]));
    let (_, first_id, _) = peer.read();
    let (_, second_id, call) = peer.read();
    assert!(matches!(call, Control::Call { method, .. } if method == "A.Second"));

    let one = br#"{"t":"result","value":"one"}"#;
    let two = br#"{"t":"result","value":"two"}"#;
    peer.frame(Lane::Control, first_id, true, &one[..10]);
    peer.frame(Lane::Control, second_id, true, &two[..5]);
    peer.send(Lane::Event, 1, json!({ "channel": "c", "payload": 1 }));
    peer.frame(Lane::Control, second_id, false, &two[5..]);
    peer.frame(Lane::Control, first_id, false, &one[10..]);

    assert_eq!(within(move || second.wait_blocking()), Ok(json!("two")));
    assert_eq!(events.try_recv().unwrap().channel, "c");
    assert_eq!(within(move || first.wait_blocking()), Ok(json!("one")));
}

#[test]
fn an_ended_backend_fails_what_waits() {
    let (backend, mut peer) = connected(None);
    let events = backend.events();
    let stream = backend.open_stream(StreamName::Engine).unwrap();
    let call = backend.call_raw("A.B", json!([]));
    let (_, stream_id, open) = peer.read();
    assert!(matches!(open, Control::Open { .. }));
    peer.read();
    peer.frame(Lane::Engine, stream_id, false, b"last");
    drop(peer);
    assert!(matches!(
        within(move || call.wait_blocking()),
        Err(CallError::BackendGone(_))
    ));
    assert_eq!(
        within(move || stream.recv_blocking()),
        Some(b"last".to_vec())
    );
    assert!(within(move || events.recv_blocking()).is_err());
    assert!(matches!(
        backend.call_raw("A.B", json!([])).wait_blocking(),
        Err(CallError::BackendGone(_))
    ));
}

#[test]
fn a_host_call_without_a_server_is_unavailable_and_with_one_is_answered() {
    let (backend, mut peer) = connected(None);
    let call = json!({ "t": "call", "method": "clipboard.text", "args": {} });
    peer.send(Lane::Host, 7, call.clone());
    let (lane, id, answer) = peer.read();
    assert_eq!((lane, id), (Lane::Host, 7));
    assert!(matches!(
        answer,
        Control::Error { error } if error.code == codes::UNAVAILABLE
    ));

    backend.serve_host(Arc::new(FakeHost::default()));
    peer.send(Lane::Host, 8, call);
    assert_eq!(
        peer.read(),
        (
            Lane::Host,
            8,
            Control::Result {
                value: json!({ "text": "", "ok": false })
            }
        )
    );
}

/// Works until cancelled, then answers with what it had by then.
struct Stoppable;

impl DoorCalls for Stoppable {
    fn answer(&self, _: &str, _: Json, cancel: &HostCancel) -> HostResult<Json> {
        block_on(cancel.cancelled());
        Ok(json!({ "stdout": "part" }))
    }
}

#[test]
fn a_cancelled_door_call_ends_its_work_and_is_still_answered() {
    let (sidecar, mut peer) = pair(SCHEMA_HASH, None);
    let sidecar = sidecar.unwrap();
    sidecar.shared.state().doors = Some(Arc::new(Stoppable));
    peer.read();
    let call = json!({ "t": "call", "method": "DoorGit.Run", "args": {} });
    peer.send(Lane::Host, 7, call);
    peer.send(Lane::Host, 7, json!({ "t": "cancel" }));
    let value = json!({ "stdout": "part" });
    assert_eq!(
        within(move || peer.read()),
        (Lane::Host, 7, Control::Result { value })
    );
}

#[test]
fn an_engine_frame_the_web_stream_takes_crosses_both_ways() {
    let (backend, mut peer) = connected(None);
    let stream = backend.open_stream(StreamName::Engine).unwrap();
    let (_, id, _) = peer.read();
    let big = vec![7; 48 << 20];
    stream.send(big.clone()).unwrap();
    let (lane, got_id, payload) = peer.from.next().unwrap().expect("input ended");
    assert_eq!((lane, got_id), (Lane::Engine, id));
    assert!(payload == big, "{} bytes arrived", payload.len());

    let chunks = big.chunks(MAX_CHUNK);
    let last = chunks.len() - 1;
    for (i, chunk) in chunks.enumerate() {
        peer.frame(Lane::Engine, id, i < last, chunk);
    }
    let got = within(move || stream.recv_blocking()).expect("stream closed");
    assert!(got == big, "{} bytes arrived", got.len());
}

#[test]
fn a_null_result_reads_as_an_empty_list() {
    let (backend, mut peer) = connected(None);
    let call = backend.call_raw("A.B", json!([])).typed::<Vec<String>>();
    let (_, id, _) = peer.read();
    peer.send(Lane::Control, id, json!({ "t": "result", "value": null }));
    assert_eq!(within(move || call.wait_blocking()), Ok(Vec::new()));
}

/// The hello a matching backend sends, as a file a shell script can print.
fn hello_file(name: &str) -> PathBuf {
    let hello = json!({ "t": "hello", "protocol": PROTOCOL, "schema": SCHEMA_HASH, "app": "sh" });
    let mut bytes = Vec::new();
    Frame {
        lane: Lane::Control,
        more: false,
        id: 0,
        payload: serde_json::to_vec(&hello).unwrap(),
    }
    .encode(&mut bytes)
    .unwrap();
    let path = std::env::temp_dir().join(format!("kira-backend-{name}-{}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

fn shell(script: &str, argument: &std::path::Path) -> StartOptions {
    let mut options = StartOptions::new("sh", "0.0.0");
    options.args = vec!["-c".into(), script.into(), "sh".into(), argument.into()];
    options
}

#[test]
fn a_child_that_dies_reports_its_stderr_to_pending_calls() {
    let hello = hello_file("dies");
    let backend = start(shell(
        r#"cat "$1"; sleep 0.5; echo boom >&2; exit 3"#,
        &hello,
    ))
    .unwrap();
    let call = backend.call_raw("A.B", json!([]));
    let Err(CallError::BackendGone(gone)) = within(move || call.wait_blocking()) else {
        panic!("the call did not fail");
    };
    assert!(gone.stderr.contains("boom"), "{gone}");
    assert!(gone.reason.contains('3'), "{gone}");
    std::fs::remove_file(hello).unwrap();
}

#[test]
fn a_child_that_exits_before_hello_is_a_start_error() {
    let error = start(shell("echo nope >&2; exit 1", "unused".as_ref()));
    assert!(matches!(
        error.err(),
        Some(StartError::Failed(gone)) if gone.stderr.contains("nope")
    ));
}

#[test]
fn shutdown_kills_a_child_that_ignores_its_stdin() {
    let hello = hello_file("stays");
    let mut options = shell(r#"cat "$1"; exec sleep 60"#, &hello);
    options.shutdown_grace = Duration::from_millis(200);
    let backend = start(options).unwrap();
    within(move || backend.shutdown());
    std::fs::remove_file(hello).unwrap();
}

#[test]
fn only_a_large_result_method_takes_a_result_over_the_lane_limit() {
    let (backend, mut peer) = connected(None);
    let mut result = RESULT_PREFIX.to_vec();
    result.push(b'"');
    result.resize(result.len() + MAX_JSON_MESSAGE, b'a');
    result.extend_from_slice(b"\"}");

    let call = backend.call_raw("HttpService.Send", json!([]));
    let (_, id, _) = peer.read();
    let other = backend.call_raw("Other.Method", json!([]));
    let (_, other_id, _) = peer.read();
    let sent = result.clone();
    let writer = std::thread::spawn(move || {
        for (id, message) in [(id, &sent), (other_id, &result)] {
            let mut chunks = message.chunks(MAX_CHUNK).peekable();
            while let Some(chunk) = chunks.next() {
                let mut bytes = Vec::new();
                let frame = Frame {
                    lane: Lane::Control,
                    more: chunks.peek().is_some(),
                    id,
                    payload: chunk.to_vec(),
                };
                frame.encode(&mut bytes).unwrap();
                // The reader goes away at the refused message.
                if peer.to.write_all(&bytes).is_err() {
                    return;
                }
            }
        }
    });

    let value = within(move || call.wait_blocking()).unwrap();
    assert_eq!(value.as_str().map(str::len), Some(MAX_JSON_MESSAGE));
    assert!(matches!(
        within(move || other.wait_blocking()),
        Err(CallError::BackendGone(_))
    ));
    writer.join().unwrap();
}
