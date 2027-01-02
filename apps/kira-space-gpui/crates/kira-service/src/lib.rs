//! The base of the Rust backend: what every service is built on.

#![forbid(unsafe_code)]

mod args;
mod backend;
mod batch;
mod clock;
mod ctx;
mod door;
mod error;
mod events;
mod flight;
mod host;
mod keyed_lock;
mod runtime;
mod service;
mod shell;
mod stream;
pub mod testkit;
mod unported;
mod upstream;

pub use args::Args;
pub use backend::{Config, start};
pub use batch::Batch;
pub use clock::{Clock, SystemClock};
pub use ctx::Ctx;
pub use door::{Doors, Loss};
pub use error::{ServiceError, codes};
pub use events::Emitter;
pub use flight::Flight;
pub use futures_util::future::BoxFuture;
pub use host::Host;
pub use keyed_lock::{KeyedGuard, KeyedLock};
pub use kira_log as log;
pub use runtime::Running;
pub use service::{BuildError, Registry, Service};
pub use shell::{QuitAnswer, Shell};
pub use stream::ServerStream;
pub use unported::NOT_PORTED;
pub use upstream::Upstream;
