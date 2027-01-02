//! Programs the backend and the runner start, and what they need around them. No thread and no
//! task of its own: every function is one future.

#![forbid(unsafe_code)]

pub mod detach;
pub mod drain;
mod forward;
pub mod handoff;
pub mod lines;
pub mod locate;
pub mod probe;
pub mod pty;
pub mod roots;
pub mod run;
pub mod shell;
pub mod socket;
pub mod start;
pub mod stream;
pub mod text;
pub mod tool;
pub mod user_env;

pub use detach::start_detached;
pub use run::{
    Env, Exit, Group, Kill, OnStart, Options, Sink, Stdin, env_value, own_env, run, signal_group,
};
pub use rustix::process::{Pid, Signal};
