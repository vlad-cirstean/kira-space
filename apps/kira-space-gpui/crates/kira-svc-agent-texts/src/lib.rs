//! Settings' list, save and preview of the agent texts, and the overrides the Go data program
//! takes.

#![forbid(unsafe_code)]

mod service;
mod views;

pub use service::{LlmPromptsService, Versioned};

#[cfg(test)]
mod tests;
