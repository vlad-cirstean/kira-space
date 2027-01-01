//! The tool that asks for a new task. Only an orchestrator task has it, so spawn depth is 1.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::space::MAX_HANDOVER_BYTES;

pub(crate) const MAX_TITLE_CHARS: usize = 200;
pub(crate) const MAX_REPOS: usize = 10;

/// A repo of a child task, by nickname, name or code repo id.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTaskRepo {
    pub repo: String,
    /// The ref the child's branch starts from.
    #[serde(default)]
    pub base: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTaskArgs {
    pub title: String,
    #[serde(default)]
    pub workflow: String,
    #[serde(default)]
    pub repos: Option<Vec<CreateTaskRepo>>,
    /// Becomes the child's first handover.
    pub brief: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskOutcome {
    Created,
    Denied,
    Timeout,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskResult {
    #[schemars(with = "String")]
    pub outcome: TaskOutcome,
    /// Set when the child was created.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub task_id: String,
    pub title: String,
    pub next: String,
}

/// `args` trimmed, or why one field is out of bounds.
pub(crate) fn clean(mut args: CreateTaskArgs) -> Result<CreateTaskArgs, String> {
    args.title = args.title.trim().to_owned();
    args.workflow = args.workflow.trim().to_owned();
    args.brief = args.brief.trim().to_owned();
    if args.title.is_empty() || args.title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!("title needs 1 to {MAX_TITLE_CHARS} characters."));
    }
    if args.brief.is_empty() {
        return Err("brief is required: what the child task must do.".into());
    }
    if args.brief.len() > MAX_HANDOVER_BYTES {
        return Err(format!(
            "brief is too long: at most {MAX_HANDOVER_BYTES} bytes."
        ));
    }
    let repos = args.repos.get_or_insert_default();
    if repos.len() > MAX_REPOS {
        return Err(format!("repos has at most {MAX_REPOS} entries."));
    }
    for entry in repos {
        entry.repo = entry.repo.trim().to_owned();
        entry.base = entry.base.trim().to_owned();
        if entry.repo.is_empty() {
            return Err("Every repos entry needs a repo.".into());
        }
    }
    Ok(args)
}
