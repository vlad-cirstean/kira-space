//! The state each space tab kind keeps, in the JSON the web app stores. A field has a default
//! where the web schema has one; a field without one makes a stored row that lacks it unreadable,
//! which resets the tab.

use kira_wire::Json;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// The colours a rail may carry; the storable set, wider than the offered one.
pub const PALETTE_COLORS: [&str; 15] = [
    "none", "red", "orange", "amber", "olive", "lime", "green", "teal", "cyan", "sky", "blue",
    "indigo", "violet", "magenta", "grey",
];

pub const LAUNCH_KINDS: [&str; 3] = ["shell", "agent", "script"];

fn none_color() -> String {
    "none".to_owned()
}

fn shell() -> String {
    "shell".to_owned()
}

/// A state of this shape that can tell whether its values are in range.
pub trait TabState: Serialize + DeserializeOwned {
    fn valid(&self) -> bool {
        true
    }

    /// The stored state in today's shape; `None` when it cannot be read.
    fn parse(stored: Json) -> Option<Json> {
        let state: Self = serde_json::from_value(stored).ok()?;
        if !state.valid() {
            return None;
        }
        serde_json::to_value(state).ok()
    }
}

fn line_valid(line: Option<i64>) -> bool {
    line.is_none_or(|line| line >= 1)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RepoGraphState {
    #[serde(rename = "viewState", default)]
    pub view_state: Option<Json>,
    #[serde(rename = "reviewSession", default)]
    pub review_session: Option<Json>,
}

impl TabState for RepoGraphState {}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RepoFileState {
    #[serde(rename = "revealLine", default)]
    pub reveal_line: Option<i64>,
    #[serde(rename = "markdownReading", default)]
    pub markdown_reading: bool,
    /// Shows the file at this revision, read-only.
    #[serde(default)]
    pub rev: Option<String>,
}

impl TabState for RepoFileState {
    fn valid(&self) -> bool {
        line_valid(self.reveal_line)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LocalFileState {
    #[serde(rename = "revealLine", default)]
    pub reveal_line: Option<i64>,
    #[serde(rename = "markdownReading", default)]
    pub markdown_reading: bool,
}

impl TabState for LocalFileState {
    fn valid(&self) -> bool {
        line_valid(self.reveal_line)
    }
}

/// A review diff's target.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRef {
    pub branch: String,
    #[serde(rename = "branchTip")]
    pub branch_tip: String,
    #[serde(rename = "leftLabel")]
    pub left_label: String,
}

/// An uncommitted file of a task branch's worktree.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Working {
    #[serde(rename = "branchId")]
    pub branch_id: String,
}

/// Both sides empty is HEAD against the worktree.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RepoDiffState {
    #[serde(default)]
    pub left: Option<String>,
    #[serde(default)]
    pub right: Option<String>,
    #[serde(rename = "leftLabel", default)]
    pub left_label: Option<String>,
    #[serde(rename = "rightLabel", default)]
    pub right_label: Option<String>,
    #[serde(default)]
    pub review: Option<ReviewRef>,
    #[serde(default)]
    pub working: Option<Working>,
}

impl TabState for RepoDiffState {}

/// One commit's changed files; the revisions and labels have no default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RepoMultiDiffState {
    pub left: String,
    pub right: String,
    #[serde(rename = "leftLabel")]
    pub left_label: String,
    #[serde(rename = "rightLabel")]
    pub right_label: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub review: Option<ReviewRef>,
}

impl TabState for RepoMultiDiffState {}

/// The terminal tab keeps the launch, not the process. `launchToken` and `prepared` are never
/// copied by a duplicate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerminalState {
    pub cwd: String,
    #[serde(rename = "codeRepoId")]
    pub code_repo_id: String,
    #[serde(default)]
    pub command: String,
    /// The tab's own title; empty falls back to the cwd's basename.
    #[serde(default)]
    pub label: String,
    #[serde(default = "none_color")]
    pub color: String,
    #[serde(rename = "launchKind", default = "shell")]
    pub launch_kind: String,
    #[serde(rename = "scriptId", default)]
    pub script_id: String,
    #[serde(rename = "launchToken", default)]
    pub launch_token: String,
    #[serde(rename = "taskId", default)]
    pub task_id: String,
    #[serde(rename = "branchId", default)]
    pub branch_id: String,
    #[serde(default)]
    pub prepared: String,
}

impl Default for TerminalState {
    fn default() -> Self {
        Self {
            cwd: String::new(),
            code_repo_id: String::new(),
            command: String::new(),
            label: String::new(),
            color: none_color(),
            launch_kind: shell(),
            script_id: String::new(),
            launch_token: String::new(),
            task_id: String::new(),
            branch_id: String::new(),
            prepared: String::new(),
        }
    }
}

impl TabState for TerminalState {
    fn valid(&self) -> bool {
        PALETTE_COLORS.contains(&self.color.as_str())
            && LAUNCH_KINDS.contains(&self.launch_kind.as_str())
    }
}

/// A smart script run's tab: the run it follows and the script's name at open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptRunState {
    #[serde(rename = "runId")]
    pub run_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(rename = "scriptId", default)]
    pub script_id: String,
    #[serde(rename = "taskId", default)]
    pub task_id: String,
    #[serde(rename = "branchId", default)]
    pub branch_id: String,
}

impl TabState for ScriptRunState {}

/// The JSON of a state value; the types here always encode.
pub fn to_json<S: Serialize>(state: &S) -> Json {
    serde_json::to_value(state).unwrap_or(Json::Null)
}
