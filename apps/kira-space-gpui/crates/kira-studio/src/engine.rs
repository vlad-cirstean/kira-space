//! Data operations on the engine stream (read, count, preview, mutate, execute).

use std::rc::Rc;

use gpui::{App, Global, Task};
use serde_json::Value;

/// A refused data operation.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineError {
    pub code: String,
    pub message: String,
    pub details: Option<Value>,
}

impl EngineError {
    /// A failure raised on this side of the stream: no engine code.
    pub fn local(message: impl Into<String>) -> Self {
        Self {
            code: String::new(),
            message: message.into(),
            details: None,
        }
    }
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for EngineError {}

/// The one data port of the app. The slice that owns the stream installs it.
pub trait Engine {
    /// Sends operation `op` and answers the raw frame, which `kira_wire` reads. Data operations
    /// carry no timeout: only `ops cancel` ends a running one, and dropping the task stops
    /// waiting for it.
    fn request(&self, op: &str, payload: Value, cx: &mut App)
    -> Task<Result<Vec<u8>, EngineError>>;
}

struct Installed(Rc<dyn Engine>);

impl Global for Installed {}

pub fn install(engine: Rc<dyn Engine>, cx: &mut App) {
    cx.set_global(Installed(engine));
}

/// `None` until a slice installed one.
pub fn engine(cx: &App) -> Option<Rc<dyn Engine>> {
    cx.try_global::<Installed>()
        .map(|installed| installed.0.clone())
}
