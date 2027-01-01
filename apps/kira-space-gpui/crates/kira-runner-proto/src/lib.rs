//! The link between the Kira desktop and a runner: the bytes are the Go runner's.

#![forbid(unsafe_code)]

mod codec;
mod frame;
pub mod message;
pub mod mux;
pub mod payload;
mod wire;

pub use frame::{MAX_FRAME, ProtoError, encode_frame, read_frame, write_frame};
pub use message::Message;
