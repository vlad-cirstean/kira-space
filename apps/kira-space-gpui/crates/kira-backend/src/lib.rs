//! The desktop side of the sidecar protocol: the [`Backend`] the app talks to, the child process
//! behind it ([`start`]), and the frame codec and messages both sides share.
//! The format is in `docs/architecture/gpui-backend.md`.

mod backend;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod frame;
mod guard;
mod host;
pub mod message;
mod pump;
pub mod relay;
mod sidecar;

pub use backend::{
    Backend, BackendGone, Call, CallError, Replier, Stream, StreamError, StreamSink,
};
pub use guard::{guard, guard_future};
pub use host::{HostCalls, HostResult, codes};
pub use pump::Pump;
pub use sidecar::{StartError, StartOptions, start};
