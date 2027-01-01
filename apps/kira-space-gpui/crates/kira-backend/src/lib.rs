//! Both sides of the sidecar protocol: the [`Backend`] the app talks to, the child process behind
//! it ([`start`]), the end a program answers it with ([`serve`]), and the frame codec and messages
//! both sides share.
//! The format is in `docs/architecture/gpui-backend.md`.

mod backend;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod frame;
mod guard;
mod host;
mod inbound;
pub mod message;
mod outbound;
mod pump;
pub mod relay;
mod server;
mod sidecar;
#[cfg(any(test, feature = "fake"))]
pub mod testkit;

pub use backend::{
    Backend, BackendGone, Call, CallError, Replier, Stream, StreamError, StreamSink, stream_limit,
};
pub use guard::{guard, guard_future};
pub use host::{DoorCalls, HostCalls, HostCancel, HostResult, codes, is_door_call};
pub use pump::Pump;
pub use server::{RemoteHost, Served, serve};
pub use sidecar::{StartError, StartOptions, start};
