//! The app's one query cache, over the one backend.

use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Global};
use kira_backend::message::StreamName;
use kira_backend::{Backend, Stream};
/// What a call hands a view: views never depend on `kira-backend` themselves.
pub use kira_backend::{Call, CallError};
use kira_wire::Method;
use serde::Serialize;
use serde::de::DeserializeOwned;
use swr_core::{CancellationPolicy, QueryOptions, SwrClient};
use swr_gpui::GpuiRuntime;

use crate::key::{Key, Prefix};

/// How long an entry without a reader stays.
const IDLE: Duration = Duration::from_secs(5 * 60);

pub(crate) struct Client {
    pub(crate) swr: SwrClient,
    pub(crate) backend: Arc<dyn Backend>,
}

impl Global for Client {}

/// How long an answer stays once nothing reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keep {
    #[default]
    Idle,
    /// For a key with few values, whose use removes it.
    WhileOpen,
}

impl Keep {
    /// The web client's defaults: never stale by time, no retry, no focus or reconnect fetch.
    pub(crate) fn options(self) -> QueryOptions {
        QueryOptions {
            stale_time: Duration::MAX,
            gc_time: match self {
                Self::Idle => IDLE,
                Self::WhileOpen => Duration::MAX,
            },
            revalidate_on_focus: false,
            revalidate_on_online: false,
            ..QueryOptions::default()
        }
    }
}

/// Sets up the cache. Once, before the first query.
pub fn install(backend: Arc<dyn Backend>, cx: &mut App) {
    let swr = SwrClient::builder()
        .default_options(Keep::default().options())
        .cancellation_policy(CancellationPolicy::CancelWhenUnused)
        .build(Arc::new(GpuiRuntime::new(cx)));
    cx.set_global(Client { swr, backend });
}

/// One uncached call, for writes and commands. Views use a query or a mutation instead.
pub fn call<A: Serialize, R: DeserializeOwned>(method: Method<A, R>, args: A, cx: &App) -> Call<R> {
    cx.global::<Client>().backend.call(method, args)
}

/// Opens one stream of the app's backend; `core::streams` runs requests over it.
pub fn open_stream(name: StreamName, cx: &App) -> Result<Stream, CallError> {
    cx.global::<Client>().backend.open_stream(name)
}

/// Writes `value` as the fresh answer of `key`, for a write whose result is already known.
pub fn set<A: Serialize, R: Send + Sync + 'static>(key: &Key<A, R>, value: R, cx: &App) {
    cx.global::<Client>()
        .swr
        .set::<_, R, CallError>(key.segments(), value);
}

/// [`set`] by method and arguments, for a write that returns what `method` would read. Arguments
/// that do not encode have no key, so nothing to write.
pub fn set_answer<A: Serialize, R: Send + Sync + 'static>(
    method: Method<A, R>,
    args: A,
    value: R,
    cx: &App,
) {
    if let Ok(key) = Key::new(method, &args) {
        set(&key, value, cx);
    }
}

/// Marks every answer under `prefix` stale; those with a reader are fetched again.
pub fn invalidate(prefix: &Prefix, cx: &App) {
    cx.global::<Client>().swr.invalidate(prefix.segments());
}

/// Marks every answer stale; those with a reader are fetched again.
pub(crate) fn invalidate_all(cx: &App) {
    if let Some(client) = cx.try_global::<Client>() {
        client.swr.invalidate(Vec::<swr_core::Segment>::new());
    }
}
