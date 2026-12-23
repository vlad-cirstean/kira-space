//! The running agents, as the status bar and the operations panel show them.

use std::rc::Rc;

use gpui::{App, Global};

/// What the running agents of one kind add up to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindCount {
    /// The activity kind, as `data-kind` shows it.
    pub kind: String,
    pub count: usize,
}

/// The session the status item opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopSession {
    pub session_id: String,
    pub task_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentsSummary {
    pub total: usize,
    /// How many wait for the user.
    pub input: usize,
    /// Most urgent first.
    pub rows: Vec<KindCount>,
    pub top: Option<TopSession>,
}

/// Answers from the session list and the live activity of each agent tab.
pub trait Agents {
    fn summary(&self, cx: &App) -> AgentsSummary;
}

struct Installed(Rc<dyn Agents>);

impl Global for Installed {}

pub fn install(agents: Rc<dyn Agents>, cx: &mut App) {
    cx.set_global(Installed(agents));
}

/// Empty until the ADE installed its answers.
pub fn summary(cx: &App) -> AgentsSummary {
    cx.try_global::<Installed>()
        .map(|installed| installed.0.clone())
        .map_or_else(AgentsSummary::default, |agents| agents.summary(cx))
}
