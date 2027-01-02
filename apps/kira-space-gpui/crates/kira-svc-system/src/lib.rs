//! What the app asks of the system: keeping the machine awake, its own figures and the consent
//! gate in front of a saved secret.

#![forbid(unsafe_code)]

pub mod keep_awake;
pub mod local_auth;
pub mod metrics;
mod service;

pub use service::{Agents, ConsentService, FiguresService, KeepAwakeService, MakeDriver};
