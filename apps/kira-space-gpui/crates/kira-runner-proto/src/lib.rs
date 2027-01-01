//! The link between the Kira desktop and a runner: the bytes are the Go runner's.

#![forbid(unsafe_code)]

mod child;
mod codec;
mod frame;
pub mod gitbridge;
mod handshake;
pub mod hook_fallback;
pub mod message;
pub mod mux;
pub mod payload;
mod relay;
mod service;
pub mod transport;
mod wire;

pub use child::Stderr;
pub use frame::{MAX_FRAME, ProtoError, encode_frame, read_frame, write_frame};
pub use handshake::{
    CURRENT_PROTO, HANDSHAKE_TIMEOUT, HandshakeError, MAGIC, ServerInfo, client_handshake,
    server_handshake,
};
pub use message::Message;
pub use relay::relay;
pub use service::Service;

/// The background work of a session or of a process. The caller spawns it and keeps track of it:
/// nothing moves until it runs, and dropping it ends what it drives.
pub type Driver = kira_process::stream::Driver;
