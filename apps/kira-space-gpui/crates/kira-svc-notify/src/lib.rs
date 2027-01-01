//! Desktop notes about agents and script runs, and `AgentNotifyService`. A note shows on a locked
//! screen: its body is one cut line of the agent's words, and only when the person asked for that.

#![forbid(unsafe_code)]

mod notifier;
mod service;
mod subjects;

#[cfg(test)]
mod tests;

pub use notifier::Notifier;
pub use service::AgentNotifyService;
pub use subjects::{
    AgentEvent, Clicked, EventKind, NoSubjects, RunState, ScriptRun, Subjects, Target,
};
