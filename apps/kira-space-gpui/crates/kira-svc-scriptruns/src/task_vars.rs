//! A run for a task: what to pick first, the task's variables and its branch's worktree.

use std::sync::Arc;

use kira_base::script_vars::{self, BUILTIN_VARS};
use kira_messages::messages::catalog::backend::{
    CORE_SCRIPT_RUN_BRANCH_CANNOT_RUN_BODY, CORE_SCRIPT_RUN_TASK_NO_BRANCH_BODY,
    CORE_SCRIPT_RUN_TASKS_SPACE_ONLY_BODY,
};
use kira_svc_scripts::compose::known_vars;
use kira_svc_scripts::model::{DIR_MODE_WORKTREE, KIND_SMART};
use kira_wire::Secret;
use kira_wire::scriptruns::{EnvVar, RunAde, RunArgs};
use kira_wire::scripts::{CustomScript, Dir};

use crate::error::RunError;
use crate::model::RunMode;
use crate::plan::Draft;
use crate::seams::{TaskContext, Tasks};

/// The variables that need a branch.
const BRANCH_VARS: [&str; 4] = ["repo", "branch", "base", "worktree"];
/// What `missing` names when a pick is needed.
const MISSING_TASK: &str = "task";
const MISSING_BRANCH: &str = "branch";

/// Resolves the task variables `text` uses. Without a task board a task is refused and the
/// variables stay literal.
pub(crate) fn apply(
    tasks: Option<&Arc<dyn Tasks>>,
    script: &CustomScript,
    args: &RunArgs,
    text: &str,
    mode: &RunMode,
    draft: &mut Draft,
) -> Result<(), RunError> {
    let Some(tasks) = tasks else {
        if args.task_id.is_empty() {
            return Ok(());
        }
        return Err(RunError::bad_request(
            CORE_SCRIPT_RUN_TASKS_SPACE_ONLY_BODY.text(),
        ));
    };
    let used = known_vars(text, &[]);
    if args.task_id.is_empty() {
        return ask_task(tasks.as_ref(), !used.is_empty(), args.list_tasks, draft);
    }
    let context = tasks
        .context(&args.task_id, &args.branch_id)
        .map_err(|error| RunError::bad_request(error.to_string()))?;
    if !args.branch_id.is_empty() && context.branch.is_none() {
        return Err(RunError::bad_request(
            CORE_SCRIPT_RUN_BRANCH_CANNOT_RUN_BODY.text(),
        ));
    }
    ask_branch(script, &context, &used, draft);
    add_variables(&context, draft);
    let Some(branch) = context.branch.clone() else {
        return Ok(());
    };
    if let Some(ade) = draft.preview.ade.as_mut() {
        ade.branch_id.clone_from(&branch.id);
        ade.branch_label.clone_from(&branch.label);
    }
    if !script.use_ade_dir {
        return Ok(());
    }
    // The script runs in the branch's worktree, which a smart or headless run also needs free.
    draft.dir = Dir {
        mode: DIR_MODE_WORKTREE.to_owned(),
        path: context.worktree,
        branch: branch.label,
        pending: context.pending,
        ..Dir::default()
    };
    draft.block(context.preparing);
    if (script.kind == KIND_SMART || mode.headless) && !mode.claimed {
        draft.block(tasks.busy(&branch.id));
    }
    Ok(())
}

/// Asks for a task when the text uses a task variable; `list` only fills the choices.
fn ask_task(tasks: &dyn Tasks, used: bool, list: bool, draft: &mut Draft) -> Result<(), RunError> {
    if !used && !list {
        return Ok(());
    }
    draft.preview.needs.tasks = tasks.tasks()?;
    if used {
        draft.preview.missing.push(MISSING_TASK.to_owned());
    }
    Ok(())
}

/// Asks for a branch when a branch variable is used or the worktree folder applies.
fn ask_branch(script: &CustomScript, context: &TaskContext, used: &[String], draft: &mut Draft) {
    if context.branch.is_some() {
        return;
    }
    let enabled = context.branches.iter().any(|branch| !branch.disabled);
    let needed = (script.use_ade_dir && enabled)
        || used.iter().any(|name| BRANCH_VARS.contains(&name.as_str()));
    if !needed {
        return;
    }
    if enabled {
        draft.preview.needs.branches.clone_from(&context.branches);
        draft.preview.missing.push(MISSING_BRANCH.to_owned());
    } else {
        draft.block(CORE_SCRIPT_RUN_TASK_NO_BRANCH_BODY.text());
    }
}

/// Adds the built-in variables to the prompt values and ahead of the other variables.
fn add_variables(context: &TaskContext, draft: &mut Draft) {
    let mut shown = Vec::new();
    let mut env = Vec::new();
    for name in BUILTIN_VARS {
        let Some(value) = context.vars.get(name) else {
            continue;
        };
        draft.rendered.insert(name.to_owned(), value.clone());
        let env_name = script_vars::builtin_env(name);
        env.push((env_name.clone(), Secret(value.clone())));
        shown.push(EnvVar {
            name: env_name,
            value: value.clone(),
            from_var: name.to_owned(),
            ..EnvVar::default()
        });
    }
    shown.append(&mut draft.preview.env);
    env.append(&mut draft.env);
    draft.preview.env = shown;
    draft.env = env;
    draft.preview.ade = Some(RunAde {
        task_id: context.task_id.clone(),
        task_title: context.task_title.clone(),
        ..RunAde::default()
    });
}
