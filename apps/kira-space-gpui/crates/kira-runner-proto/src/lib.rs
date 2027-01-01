//! The link between the Kira desktop and a runner: the bytes are the Go runner's.

#![forbid(unsafe_code)]

mod child;
mod codec;
mod frame;
mod handshake;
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
