//! The typed data operations over [`crate::engine::Engine`]. Payload keys keep the web's order and
//! nulls, which the engine's test double matches on.

use gpui::{App, Task};
use kira_query::client;
use kira_wire::bridge::{OPS_SERVICE_CANCEL, OpsCancelArgs};
use kira_wire::model::{MutationRowOp, SortSpec};
use serde_json::{Value, json};

use crate::engine::{self, EngineError};
use crate::frame::{self, Frame, Payload, Transaction};
use crate::page::Page;

/// Where a read starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cursor {
    Offset(i64),
    After(String),
    Before(String),
}

impl Cursor {
    fn wire(&self) -> Value {
        match self {
            Self::Offset(offset) => json!({ "mode": "offset", "offset": offset }),
            Self::After(token) => json!({ "mode": "after", "token": token }),
            Self::Before(token) => json!({ "mode": "before", "token": token }),
        }
    }
}

/// What a tab reads: the object and how it is paged, filtered and sorted.
#[derive(Clone, Debug)]
pub struct Read {
    pub op_id: String,
    pub tab_id: String,
    pub connection_id: String,
    pub path: String,
    pub projection: Option<Vec<String>>,
    pub filter: Option<String>,
    pub sort: Option<SortSpec>,
    pub page_size: i64,
    pub cursor: Cursor,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Count {
    pub value: f64,
    pub exact: bool,
    pub stale: bool,
}

/// Which cached results of an object to drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    All,
    Pages,
}

fn broken(message: impl Into<String>) -> EngineError {
    EngineError {
        code: String::new(),
        message: message.into(),
        details: None,
    }
}

/// Sends `op` and takes what `pick` wants from the reply.
fn send<T: 'static>(
    op: &'static str,
    payload: Value,
    pick: fn(Payload) -> Option<T>,
    cx: &mut App,
) -> Task<Result<T, EngineError>> {
    let Some(engine) = engine::engine(cx) else {
        return Task::ready(Err(broken("the engine stream is not available")));
    };
    let reply = engine.request(op, payload, cx);
    cx.spawn(async move |_| {
        let bytes = reply.await?;
        match frame::decode(&bytes).map_err(|error| broken(error.to_string()))? {
            Frame::Response { result, .. } => {
                pick(result?).ok_or_else(|| broken(format!("{op}: unexpected reply")))
            }
            Frame::Event { .. } => Err(broken(format!("{op}: answered by an event"))),
        }
    })
}

pub fn read(read: &Read, cx: &mut App) -> Task<Result<Page, EngineError>> {
    let payload = json!({
        "opId": read.op_id,
        "tabId": read.tab_id,
        "connectionId": read.connection_id,
        "path": read.path,
        "projection": read.projection,
        "filter": read.filter,
        "sort": read.sort,
        "pageSize": read.page_size,
        "cursor": read.cursor.wire(),
    });
    let pick = |payload| match payload {
        Payload::Read { page, .. } => Some(*page),
        _ => None,
    };
    send("data:read", payload, pick, cx)
}

/// What an `execute` answers.
pub struct Executed {
    pub pages: Vec<Page>,
    pub transaction: Option<Transaction>,
}

/// Runs `statements` as one operation: the adapter is all or nothing.
pub fn execute(
    op_id: &str,
    tab_id: &str,
    connection_id: &str,
    path: &str,
    statements: &[String],
    cx: &mut App,
) -> Task<Result<Executed, EngineError>> {
    let payload = json!({
        "opId": op_id,
        "tabId": tab_id,
        "connectionId": connection_id,
        "path": path,
        "statements": statements,
    });
    let pick = |payload| match payload {
        Payload::Execute { pages, transaction } => Some(Executed { pages, transaction }),
        _ => None,
    };
    send("data:execute", payload, pick, cx)
}

/// `refresh` reads an already stale count again instead of the cached one.
pub fn count(
    tab_id: &str,
    connection_id: &str,
    path: &str,
    filter: Option<&str>,
    refresh: bool,
    cx: &mut App,
) -> Task<Result<Count, EngineError>> {
    let payload = json!({
        "tabId": tab_id,
        "connectionId": connection_id,
        "path": path,
        "filter": filter,
        "refresh": refresh,
    });
    let pick = |payload| match payload {
        Payload::Count {
            value,
            exact,
            stale,
            ..
        } => Some(Count {
            value,
            exact,
            stale,
        }),
        _ => None,
    };
    send("data:count", payload, pick, cx)
}

pub fn invalidate(
    connection_id: &str,
    path: &str,
    scope: Option<Scope>,
    cx: &mut App,
) -> Task<Result<(), EngineError>> {
    let mut payload = json!({ "connectionId": connection_id, "path": path });
    if let Some(scope) = scope {
        payload["scope"] = json!(match scope {
            Scope::All => "all",
            Scope::Pages => "pages",
        });
    }
    send("data:invalidate", payload, |_| Some(()), cx)
}

/// The statements `ops` would run.
pub fn preview(
    connection_id: &str,
    path: &str,
    ops: &[MutationRowOp],
    cx: &mut App,
) -> Task<Result<Vec<String>, EngineError>> {
    let payload = json!({ "connectionId": connection_id, "path": path, "ops": ops });
    let pick = |payload| match payload {
        Payload::Preview { statements } => Some(statements),
        _ => None,
    };
    send("data:preview", payload, pick, cx)
}

/// Commits `ops`, answering the affected row count.
pub fn mutate(
    tab_id: &str,
    connection_id: &str,
    path: &str,
    ops: &[MutationRowOp],
    cx: &mut App,
) -> Task<Result<i64, EngineError>> {
    let payload = json!({
        "tabId": tab_id,
        "connectionId": connection_id,
        "path": path,
        "ops": ops,
    });
    let pick = |payload| match payload {
        Payload::Mutate { affected_rows } => Some(affected_rows),
        _ => None,
    };
    send("data:mutate", payload, pick, cx)
}

/// Streams an object into `dest`, answering the bytes written.
pub fn object_download(
    tab_id: &str,
    connection_id: &str,
    path: &str,
    dest: &str,
    cx: &mut App,
) -> Task<Result<f64, EngineError>> {
    let payload = json!({
        "tabId": tab_id,
        "connectionId": connection_id,
        "path": path,
        "destPath": dest,
    });
    let pick = |payload| match payload {
        Payload::ObjectDownload { bytes } => Some(bytes),
        _ => None,
    };
    send("data:objectDownload", payload, pick, cx)
}

/// Ends a running operation; its request then answers `E_CANCELLED`.
pub fn cancel(op_id: &str, cx: &mut App) {
    let args = OpsCancelArgs {
        op_id: op_id.to_owned(),
    };
    let call = client::call(OPS_SERVICE_CANCEL, (args,), cx);
    // The cancelled read reports the outcome; a failed cancel leaves it running.
    cx.spawn(async move |_| drop(call.await)).detach();
}
