//! The engine's endpoint, transport and client. The library is handed a resolved endpoint and
//! searches for nothing.

mod cli_context;
mod client;
mod connector;
mod endpoint;
mod error;
mod holder;
mod proxy;
mod tls;

pub use cli_context::CliContext;
pub(crate) use client::escape;
pub use client::{Client, RawBody};
pub use endpoint::{Env, Resolved, Target, list_contexts, resolve};
pub use error::EngineError;
pub use holder::Engine;
pub use tls::TlsFiles;
