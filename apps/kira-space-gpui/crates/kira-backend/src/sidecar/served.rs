//! This client against [`serve`](crate::serve) with a backend of its own behind it, over pipes.

use std::io::{PipeWriter, pipe};
use std::time::Instant;

use kira_wire::hostcall::{CLIPBOARD_TEXT, Empty, WindowState};
use kira_wire::{Json, Method};
use serde_json::json;

use super::tests::{NoProcess, within};
use super::*;
use crate::backend::Call;
use crate::fake::{Fake, FakeHost};
use crate::frame::MAX_CHUNK;
use crate::host::{DoorCalls, HostCancel, HostResult};
use crate::relay::{Policy, Relay};
use crate::{Served, serve};

const NOTE: Method<(usize,), usize> = Method::new("A.Note");

/// Closes the served side's input once the test drops it.
struct Pipes {
    client: Arc<dyn Backend>,
    served: Served,
}

fn pipes(backend: Arc<dyn Backend>, options: StartOptions) -> Pipes {
    let (client_in, served_out) = pipe().unwrap();
    let (served_in, client_out) = pipe().unwrap();
    let served = serve(backend, served_in, served_out, "test").unwrap();
    let client = connect(
        client_in,
        client_out,
        io::empty(),
        Box::new(NoProcess),
        options,
    )
    .unwrap();
    Pipes {
        client: Arc::new(client),
        served,
    }
}

fn options() -> StartOptions {
    StartOptions::new("unused", "0.0.0")
}

fn eventually(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Answers each call after an event, every seventh one larger than a frame.
fn noting() -> Arc<Fake> {
    let fake = Fake::new();
    let events = Arc::downgrade(&fake);
    fake.on(NOTE, move |(number,)| {
        let size = if number % 7 == 0 { 3 * MAX_CHUNK } else { 0 };
        if let Some(fake) = events.upgrade() {
            fake.emit(Event {
                channel: number.to_string(),
                window: None,
                focused: false,
                payload: json!("x".repeat(size)),
            });
        }
        Ok(number)
    });
    fake
}

/// Each result finds its event queued, with many in flight at once.
fn events_lead(client: &Arc<dyn Backend>) {
    let events = client.events();
    let calls: Vec<Call<usize>> = (0..600)
        .map(|number| client.call(NOTE, (number,)))
        .collect();
    let mut seen = 0;
    for (number, call) in calls.into_iter().enumerate() {
        assert_eq!(within(move || call.wait_blocking()), Ok(number));
        while let Ok(event) = events.try_recv() {
            assert_eq!(event.channel, seen.to_string());
            seen += 1;
        }
        assert!(seen > number, "event {number} came after its result");
    }
}

#[test]
fn an_event_sent_before_a_result_arrives_before_it() {
    let served = pipes(noting(), options());
    events_lead(&served.client);
}

#[test]
fn a_relay_keeps_events_ahead_on_either_side_of_the_pipes() {
    let relay = |backend: Arc<dyn Backend>| -> Arc<dyn Backend> {
        let start = || Err(StartError::Spawn(io::Error::other("no restart")));
        let exiting = Arc::default();
        Arc::new(Relay::new(backend, exiting, Policy::default(), start).unwrap())
    };
    let served = pipes(relay(noting()), options());
    events_lead(&relay(served.client.clone()));
}

#[test]
fn a_dropped_call_is_cancelled_behind_the_pipes() {
    let fake = Fake::new();
    fake.answer_later();
    let served = pipes(fake.clone(), options());
    // Before the backend can have it, or after: either way none stays open.
    drop(served.client.call_raw("A.Early", json!([])));
    let call = served.client.call_raw("A.Late", json!([]));
    eventually("the call did not arrive", || {
        fake.take_calls().iter().any(|call| call.method == "A.Late")
    });
    drop(call);
    eventually("the call stayed open", || fake.open_calls().is_empty());
}

struct Gate {
    taken: async_channel::Sender<Vec<u8>>,
    open: Mutex<mpsc::Receiver<()>>,
}

impl StreamSink for Gate {
    fn send(&self, message: Vec<u8>) -> Result<(), StreamError> {
        // Returns once the sender is dropped, for every message.
        self.open.lock().unwrap().recv().ok();
        self.taken
            .try_send(message)
            .map_err(|_| StreamError::Closed)
    }

    fn close(&self) {}
}

/// A [`Fake`] whose one stream takes nothing until the gate opens.
struct Stuck {
    fake: Arc<Fake>,
    gate: Mutex<Option<Stream>>,
}

impl Backend for Stuck {
    fn call_raw(&self, method: &str, args: Json) -> Call<Json> {
        self.fake.call_raw(method, args)
    }

    fn events(&self) -> Events {
        self.fake.events()
    }

    fn open_stream(&self, _: StreamName) -> Result<Stream, CallError> {
        self.gate.lock().unwrap().take().ok_or(CallError::TooLarge)
    }

    fn serve_host(&self, calls: Arc<dyn HostCalls>) {
        self.fake.serve_host(calls);
    }

    fn report_window(&self, state: WindowState) {
        self.fake.report_window(state);
    }

    fn request_close(&self, key: &str) -> Call<CloseAnswer> {
        self.fake.request_close(key)
    }

    fn quit(&self) {
        self.fake.quit();
    }

    fn shutdown(&self) {
        self.fake.shutdown();
    }
}

#[test]
fn a_stream_the_backend_does_not_drain_holds_up_nothing_else() {
    let (release, open) = mpsc::channel();
    let (taken, received) = async_channel::unbounded();
    let (to_app, stream) = Stream::pair(Gate {
        taken,
        open: Mutex::new(open),
    });
    let backend = Arc::new(Stuck {
        fake: noting(),
        gate: Mutex::new(Some(stream)),
    });
    let served = pipes(backend, options());
    let client = served.client.clone();
    let stream = client.open_stream(StreamName::Engine).unwrap();
    for number in 0..200u8 {
        stream.send(vec![number; MAX_CHUNK]).unwrap();
    }
    let call = client.call(NOTE, (1,));
    assert_eq!(within(move || call.wait_blocking()), Ok(1));

    drop(release);
    for number in 0..200u8 {
        let received = received.clone();
        let message = within(move || received.recv_blocking()).unwrap();
        assert!(message == vec![number; MAX_CHUNK], "message {number}");
    }
    to_app.try_send(b"back".to_vec()).unwrap();
    drop(to_app);
    let got = within(move || (stream.recv_blocking(), stream.recv_blocking()));
    assert_eq!(got, (Some(b"back".to_vec()), None));
}

struct Doors;

impl DoorCalls for Doors {
    fn answer(&self, method: &str, args: Json, _: &HostCancel) -> HostResult<Json> {
        Ok(json!([method, args]))
    }
}

#[test]
fn host_and_door_calls_reach_the_client() {
    let fake = Fake::new();
    let mut with = options();
    with.host = Some(Arc::new(FakeHost::default()));
    with.doors = Some(Arc::new(Doors));
    let served = pipes(fake.clone(), with);
    let remote = served.served.host();
    let listed = remote.clipboard_text(Empty::default()).unwrap();
    // The backend's own host server is the served side's.
    let backend = fake.clone();
    let asked = within(move || backend.host_call(CLIPBOARD_TEXT, Empty::default()));
    assert_eq!(asked, Ok(listed));
    for method in ["door.Secret", "DoorGit.Status"] {
        assert_eq!(
            remote.call_raw(method, json!({ "a": 1 })),
            Ok(json!([method, { "a": 1 }]))
        );
    }

    let without = pipes(Fake::new(), options());
    let refused = without.served.host().call_raw("door.Secret", json!({}));
    assert_eq!(refused.unwrap_err().code, codes::UNAVAILABLE);
}

#[test]
fn a_backend_that_ends_is_served_to_its_last_answer() {
    let fake = Fake::new();
    fake.answer_later();
    let served = pipes(fake.clone(), options());
    let call = served.client.call_raw("A.B", json!([]));
    eventually("the call did not arrive", || !fake.open_calls().is_empty());
    fake.exit("over");
    let Pipes { client, served } = served;
    assert_eq!(within(move || served.wait()), Ok(()));
    let Err(CallError::Remote(error)) = within(move || call.wait_blocking()) else {
        panic!("the call was not answered");
    };
    assert_eq!(error.message, "over");
    client.shutdown();
}

#[test]
fn input_that_stops_in_a_message_ends_it_and_cancels_the_calls() {
    let fake = Fake::new();
    fake.answer_later();
    let (mut from_served, served_out) = pipe().unwrap();
    let (served_in, mut to_served): (_, PipeWriter) = pipe().unwrap();
    let served = serve(fake.clone(), served_in, served_out, "test").unwrap();
    std::thread::spawn(move || io::copy(&mut from_served, &mut io::sink()));
    let mut bytes = Vec::new();
    for (id, message) in [
        json!({ "t": "hello", "protocol": PROTOCOL, "schema": SCHEMA_HASH, "app": "test" }),
        json!({ "t": "call", "method": "A.B", "args": [] }),
    ]
    .into_iter()
    .enumerate()
    {
        crate::frame::Frame {
            lane: Lane::Control,
            more: false,
            id: id as u64,
            payload: serde_json::to_vec(&message).unwrap(),
        }
        .encode(&mut bytes)
        .unwrap();
    }
    to_served.write_all(&bytes).unwrap();
    eventually("the call did not arrive", || !fake.open_calls().is_empty());
    to_served.write_all(&[9, 0]).unwrap();
    drop(to_served);
    assert_eq!(
        within(move || served.wait()),
        Err("frame cut short".to_owned())
    );
    eventually("the call stayed open", || fake.open_calls().is_empty());
}

/// Reads the served side's messages until the one answering call `id`.
fn answer_of(from: &mut Inbound<impl io::Read>, id: u64) -> Json {
    loop {
        let (lane, got, payload) = from.next().unwrap().expect("the served side ended");
        if lane == Lane::Control && got == id {
            return serde_json::from_slice(&payload).unwrap();
        }
    }
}

#[test]
fn a_cancelled_call_is_answered_exactly_once() {
    let fake = Fake::new();
    fake.answer_later();
    let (from_served, served_out) = pipe().unwrap();
    let (served_in, mut to_served): (_, PipeWriter) = pipe().unwrap();
    let served = serve(fake.clone(), served_in, served_out, "test").unwrap();
    let mut send = |id: u64, message: Json| {
        let mut bytes = Vec::new();
        crate::frame::Frame {
            lane: Lane::Control,
            more: false,
            id,
            payload: serde_json::to_vec(&message).unwrap(),
        }
        .encode(&mut bytes)
        .unwrap();
        to_served.write_all(&bytes).unwrap();
    };
    send(
        0,
        json!({ "t": "hello", "protocol": PROTOCOL, "schema": SCHEMA_HASH, "app": "test" }),
    );
    send(1, json!({ "t": "call", "method": "A.B", "args": [] }));
    eventually("the call did not arrive", || !fake.open_calls().is_empty());
    send(1, json!({ "t": "cancel" }));
    send(1, json!({ "t": "cancel" }));
    let from_served = within(move || {
        let mut from = Inbound::new(from_served);
        let answer = answer_of(&mut from, 1);
        assert_eq!(answer["error"]["code"], codes::CANCELLED, "{answer}");
        from
    });
    eventually("the call stayed open", || fake.open_calls().is_empty());
    drop(to_served);
    assert_eq!(within(move || served.wait()), Ok(()));
    let more = within(move || {
        let mut from = from_served;
        std::iter::from_fn(|| from.next().ok().flatten()).count()
    });
    assert_eq!(more, 0, "the call was answered twice");
}
