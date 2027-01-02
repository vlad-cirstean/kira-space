//! The system calls that have no safe crate: device owner authentication, the default app of a
//! file type, process figures and a child that dies with its parent.
//! Every function here is safe to call. This is the one backend crate that holds `unsafe`.

pub mod auth;
pub mod child;
pub mod file_types;
pub mod procs;
