//! What Kira's servers on a local socket or on loopback share: the HTTP/1 connection loop, plain
//! replies, and the checks of a hook request.

#![forbid(unsafe_code)]

pub mod bearer;
pub mod hook;
pub mod reply;
pub mod serve;
