//! The small records the notifier takes, and what it asks of the phases that know sessions and
//! tasks.

use std::path::Path;

/// One hook event of an agent session.
#[derive(Clone, Default)]
pub struct AgentEvent {
    pub terminal_id: String,
    pub cwd: String,
    pub kind: EventKind,
    /// From a subagent: only its call for the person counts.
    pub subagent: bool,
    /// A tool start that arms a self-wake, so the next turn end is not "finished".
    pub wakes: bool,
    pub needs_input: bool,
    /// Background tasks still running after a turn end.
    pub background: u32,
    pub last_assistant_message: String,
    pub message: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventKind {
    Prompt,
    SessionStart,
    SessionEnd,
    ToolStart,
    TurnEnd,
    Notification,
    #[default]
    Other,
}

/// One change of a script run.
#[derive(Clone, Default)]
pub struct ScriptRun {
    pub id: String,
    pub task_id: String,
    pub script_name: String,
    pub smart: bool,
    pub scheduled: bool,
    pub state: RunState,
    /// Of the outcome; the note takes it, else the summary.
    pub reason: String,
    pub summary: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunState {
    #[default]
    Running,
    Done,
    Failed,
    Blocked,
    Cancelled,
}

/// What a session belongs to. `name` is its task's title, else its repository, else the folder.
#[derive(Clone, Debug, Default)]
pub struct Target {
    pub name: String,
    pub window_key: String,
    pub record_id: String,
    pub task_id: String,
    /// The agent's label; empty reads "Agent".
    pub agent: String,
}

/// The ids a clicked agent note was sent with; empty when it had none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clicked {
    pub kind: String,
    pub terminal_id: String,
    pub window_key: String,
    pub record_id: String,
    pub task_id: String,
    pub script_run_id: String,
}

/// Neither method may call the notifier.
pub trait Subjects: Send + Sync + 'static {
    fn describe(&self, terminal_id: &str, cwd: &str) -> Target;

    /// Shows what a clicked note is about; false when it knows nothing of it.
    fn reveal(&self, note: Clicked) -> bool;
}

/// Until a phase knows sessions: the folder's name, and nothing to reveal.
pub struct NoSubjects;

impl Subjects for NoSubjects {
    fn describe(&self, _: &str, cwd: &str) -> Target {
        let folder = Path::new(cwd).file_name().unwrap_or_default();
        Target {
            name: folder.to_string_lossy().into_owned(),
            ..Target::default()
        }
    }

    fn reveal(&self, _: Clicked) -> bool {
        false
    }
}
