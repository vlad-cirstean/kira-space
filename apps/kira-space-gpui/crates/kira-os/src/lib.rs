//! The system calls that have no safe crate: device owner authentication, process figures and a
//! child that dies with its parent.
//! Every function here is safe to call. This is the one backend crate that holds `unsafe`.

pub mod auth;
pub mod child;
pub mod procs;
