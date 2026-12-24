//! Server state of the GPUI app: cached backend calls and the push events that renew them. Views
//! never see `Backend` or the cache library behind this crate.

pub mod channels;
pub mod client;
pub mod error;
mod gate;
pub mod hub;
pub mod hydrate;
pub mod key;
pub mod mutate;
pub mod query;

#[cfg(test)]
mod acceptance;
