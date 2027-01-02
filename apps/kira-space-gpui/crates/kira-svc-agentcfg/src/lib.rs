//! The app's agent settings: `settings.yaml`, and what one launch gets from it.

#![forbid(unsafe_code)]

pub mod app_secrets;
mod build;
pub use build::{event_kind, neutral_event};
pub mod context;
pub mod docs;
pub mod error;
pub mod model;
pub mod prepare;
mod rules;
mod schema;
pub mod secrets;
pub mod servers;
pub mod service;
pub mod store;
mod view;

#[cfg(test)]
mod tests;
