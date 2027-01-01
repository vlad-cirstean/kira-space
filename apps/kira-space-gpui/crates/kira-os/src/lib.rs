//! The system calls that have no safe crate: device owner authentication and process figures.
//! Every function here is safe to call. This is the one backend crate that holds `unsafe`.

pub mod auth;
pub mod procs;
