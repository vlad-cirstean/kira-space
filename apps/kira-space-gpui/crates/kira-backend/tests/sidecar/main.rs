//! The real data program on a temporary home: its lifetime and its engine stream.
//!
//! Linux only: the harness finds the program's processes through `/proc/<pid>/environ`.
#![cfg(target_os = "linux")]

mod common;
mod latency;
mod relay;
mod services;

use std::fs;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::common::{Home, TestResult, eventually};
use kira_backend::StartOptions;
use kira_backend::fake::FakeHost;
use kira_backend::message::StreamName;
use kira_wire::{bridge, connections, wire_generated};
use serde_json::json;

#[test]
fn boots_refuses_a_second_instance_and_leaves_no_process() -> TestResult {
    let _machine = common::shared();
    let home = Home::new()?;
    let backend = home.open(Arc::new(FakeHost::default()))?;
    assert!(
        !home.processes()?.is_empty(),
        "the program carries its home"
    );

    let second = home.start(Arc::new(FakeHost::default()))??;
    let refused = home.send_start(second.as_ref()).unwrap_err().to_string();
    assert!(
        refused.contains("another program holds this home"),
        "{refused}"
    );
    second.shutdown();

    // `shutdown` closes stdin, and kills only after the grace time.
    let began = Instant::now();
    backend.shutdown();
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "stdin close was not enough"
    );
    assert_eq!(home.processes()?, Vec::<String>::new());

    // The same without the client, so the exit status shows.
    let options: StartOptions = home.options(Arc::new(FakeHost::default()))?;
    let mut child = Command::new(&options.program)
        .args(&options.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    drop(child.stdin.take());
    let status = eventually("exit on stdin close", || child.try_wait().ok().flatten())?;
    assert!(status.success(), "{status}");
    assert_eq!(home.processes()?, Vec::<String>::new());
    Ok(())
}

#[test]
fn the_engine_stream_carries_a_query() -> TestResult {
    let _machine = common::shared();
    let home = Home::new()?;
    let database = home.work().join("fixture.db");
    fs::write(&database, [])?;
    let backend = home.open(Arc::new(FakeHost::default()))?;

    let connection = backend
        .call(
            bridge::CONNECTIONS_SERVICE_CREATE,
            (connections::Input {
                name: "fixture".into(),
                kind: "sqlite".into(),
                color: "teal".into(),
                mode: "fields".into(),
                database: Some(database.display().to_string()),
                ..connections::Input::default()
            },),
        )
        .wait_blocking()?;
    let id = connection.id;
    backend
        .call(
            bridge::CONNECTIONS_SERVICE_CONNECT,
            (bridge::ConnectionsIdArgs { id: id.clone() },),
        )
        .wait_blocking()?;

    let engine = backend.open_stream(StreamName::Engine)?;
    engine.send(serde_json::to_vec(&json!({
        "kind": "req", "id": 7, "op": "data:execute",
        "payload": {"opId": "00000000-0000-4000-8000-000000000001", "tabId": null, "connectionId": id, "path": "", "statements": [
            "create table t (n integer primary key)",
            "insert into t values (1), (2), (3)",
            "select n from t order by n",
        ]},
    }))?)?;
    let raw = engine.recv_blocking().ok_or("the engine stream closed")?;
    let frame = wire_generated::wire::root_as_frame(&raw)?;
    let failure = frame.error().map(|error| error.message().to_owned());
    assert!(frame.ok() && frame.id() == 7, "{failure:?}");
    let pages = frame
        .payload_as_execute_response()
        .ok_or("no execute response")?
        .pages();
    let rows = pages
        .get(pages.len() - 1)
        .body_as_tabular_page()
        .ok_or("no tabular page")?;
    assert_eq!((rows.row_count(), rows.columns().get(0).name()), (3, "n"));

    backend.shutdown();
    Ok(())
}
