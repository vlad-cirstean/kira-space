//! The actions that move a task, as one table. A bad `{action, args}` call is an invalid item
//! with a fix, never a protocol error.

use kira_agent_texts::Prompt;
use kira_agent_texts::registry as texts;
use kira_agent_texts::registry::records::NoVars;
use serde_json::{Map, Value};

use crate::steps::stray_keys;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Id {
    OperationCancel,
    StepsSet,
    StepEnter,
    StepGoto,
    StepDecide,
    WorkflowPick,
    StatusSet,
    NoteAdd,
    AgentSpawn,
    CommentReply,
    MessageSend,
    AgentRead,
    WorktreePrepare,
    StepFinish,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Int,
    Bool,
    Objects,
}

struct Field {
    name: &'static str,
    required: bool,
    kind: Kind,
}

const fn required(name: &'static str, kind: Kind) -> Field {
    Field {
        name,
        required: true,
        kind,
    }
}

const fn optional(name: &'static str, kind: Kind) -> Field {
    Field {
        name,
        required: false,
        kind,
    }
}

/// Which grants have an action.
#[derive(Clone, Copy)]
enum Roles {
    Space,
    Orchestrator,
    Agents,
}

pub(crate) struct Action {
    pub(crate) id: Id,
    pub(crate) name: &'static str,
    fields: &'static [Field],
    example: &'static str,
    /// Its line of the tool's description.
    pub(crate) line: Prompt<NoVars>,
    roles: Roles,
}

macro_rules! actions {
    ($($id:ident $name:literal $roles:ident $line:ident $example:literal [$($field:expr),*];)*) => {
        &[$(Action {
            id: Id::$id,
            name: $name,
            fields: &[$($field),*],
            example: $example,
            line: texts::$line,
            roles: Roles::$roles,
        }),*]
    };
}

static ACTIONS: &[Action] = actions! {
    OperationCancel "operation.cancel" Space HEADLESS_TOOL_STATE_ACTION_OPERATION_CANCEL
        r#""opId": "op-7""# [required("opId", Kind::Text)];
    StepsSet "steps.set" Space HEADLESS_TOOL_STATE_ACTION_STEPS_SET
        r#""steps": [{"name": "Plan", "state": "done"}]"# [required("steps", Kind::Objects)];
    StepEnter "step.enter" Orchestrator HEADLESS_TOOL_STATE_ACTION_STEP_ENTER
        r#""name": "Plan""# [required("name", Kind::Text)];
    StepGoto "step.goto" Orchestrator HEADLESS_TOOL_STATE_ACTION_STEP_GOTO
        r#""to": "Plan", "reason": "the design changed""#
        [required("to", Kind::Text), optional("reason", Kind::Text)];
    StepDecide "step.decide" Orchestrator HEADLESS_TOOL_STATE_ACTION_STEP_DECIDE
        r#""name": "Plan", "decision": "accept", "reason": "matches the goal""#
        [required("name", Kind::Text), required("decision", Kind::Text), optional("reason", Kind::Text)];
    WorkflowPick "workflow.pick" Orchestrator HEADLESS_TOOL_STATE_ACTION_WORKFLOW_PICK
        r#""workflow": "feature", "reason": "new endpoint""#
        [required("workflow", Kind::Text), optional("reason", Kind::Text)];
    StatusSet "status.set" Orchestrator HEADLESS_TOOL_STATE_ACTION_STATUS_SET
        r#""text": "review""# [required("text", Kind::Text), optional("reason", Kind::Text)];
    NoteAdd "note.add" Space HEADLESS_TOOL_STATE_ACTION_NOTE_ADD
        r#""text": "Chose option B: fewer migrations.""# [required("text", Kind::Text)];
    AgentSpawn "agent.spawn" Agents HEADLESS_TOOL_STATE_ACTION_AGENT_SPAWN
        r#""name": "reviewer", "prompt": "Review the diff of api.", "repo": "api", "model": "sonnet""#
        [required("name", Kind::Text), required("prompt", Kind::Text), optional("repo", Kind::Text),
         optional("worktree", Kind::Text), optional("provider", Kind::Text),
         optional("model", Kind::Text), optional("effort", Kind::Text)];
    CommentReply "comment.reply" Space HEADLESS_TOOL_STATE_ACTION_COMMENT_REPLY
        r#""id": "0190b5c2-comment", "text": "Renamed to isValid.", "resolve": true"#
        [required("id", Kind::Text), required("text", Kind::Text), optional("resolve", Kind::Bool)];
    MessageSend "message.send" Space HEADLESS_TOOL_STATE_ACTION_MESSAGE_SEND
        r#""to": "orchestrator", "text": "Blocked on the API key.""#
        [required("to", Kind::Text), required("text", Kind::Text), optional("branch", Kind::Text)];
    AgentRead "agent.read" Space HEADLESS_TOOL_STATE_ACTION_AGENT_READ
        r#""name": "reviewer""# [required("name", Kind::Text), optional("limit", Kind::Int)];
    WorktreePrepare "worktree.prepare" Space HEADLESS_TOOL_STATE_ACTION_WORKTREE_PREPARE
        r#""repo": "api""# [optional("repo", Kind::Text)];
    StepFinish "step.finish" Space HEADLESS_TOOL_STATE_ACTION_STEP_FINISH
        r#""status": "done""#
        [required("status", Kind::Text), optional("name", Kind::Text), optional("reason", Kind::Text)];
};

/// An action that no longer exists, and what to do instead.
const REMOVED: [(&str, &str); 7] = [
    (
        "waiting.set",
        "The orchestrator sets the task status: status.set {text}, max 20 characters. Any other agent tells it with message.send {to: \"orchestrator\", text}.",
    ),
    (
        "branch.switch",
        "Run git switch in Bash in your worktree; Kira follows it.",
    ),
    (
        "branch.rename",
        "Run git branch -m in Bash; Kira follows it.",
    ),
    ("branch.base", "Rebase in Bash; Kira follows the new base."),
    (
        "worktree.add",
        "Call state worktree.prepare; or run git worktree add in Bash under the task worktree folder.",
    ),
    (
        "worktree.remove",
        "Run git worktree remove in Bash; Kira drops the row once the branch is merged or deleted.",
    ),
    (
        "repo.declare",
        "Call agent.spawn {repo}, or add a worktree of the repo in Bash under the task worktree folder; Kira adds the repo to the task.",
    ),
];

/// What a grant may list and call.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ToolSet {
    /// `finish_step`, for a run with no Space grant.
    pub(crate) finish: bool,
    pub(crate) space: bool,
    pub(crate) orchestrator: bool,
    pub(crate) spawn: bool,
    pub(crate) agents: bool,
    /// `create_task` says it waits for the user.
    pub(crate) confirm: bool,
}

impl ToolSet {
    pub(crate) fn actions(self) -> impl Iterator<Item = &'static Action> {
        ACTIONS.iter().filter(move |action| match action.roles {
            Roles::Space => self.space,
            Roles::Orchestrator => self.orchestrator,
            Roles::Agents => self.agents,
        })
    }
}

/// `{"action": .., "args": ..}` for `action`, or for the first action when it is unknown.
pub(crate) fn example_call(action: &str) -> String {
    let known = ACTIONS.iter().find(|known| known.name == action);
    let Some(action) = known.or_else(|| ACTIONS.first()) else {
        return String::new();
    };
    format!(
        r#"{{"action": "{}", "args": {{{}}}}}"#,
        action.name, action.example
    )
}

pub(crate) fn fix_of(action: &str, why: &str) -> String {
    let text = format!("{why} Call state again with {}", example_call(action));
    format!("{}.", text.trim())
}

pub(crate) struct Invalid {
    pub(crate) message: String,
    pub(crate) fix: String,
}

fn invalid(message: impl Into<String>, fix: String) -> Invalid {
    Invalid {
        message: message.into(),
        fix,
    }
}

/// A call that passed the shape and field checks.
pub(crate) struct Decoded {
    pub(crate) action: &'static Action,
    fields: Map<String, Value>,
}

impl Decoded {
    /// The text of `field` as sent; empty when it is absent or `null`.
    pub(crate) fn raw(&self, field: &str) -> &str {
        self.fields
            .get(field)
            .and_then(Value::as_str)
            .unwrap_or_default()
    }

    pub(crate) fn text(&self, field: &str) -> &str {
        self.raw(field).trim()
    }

    pub(crate) fn flag(&self, field: &str) -> bool {
        self.fields
            .get(field)
            .and_then(Value::as_bool)
            .unwrap_or_default()
    }

    pub(crate) fn int(&self, field: &str) -> Option<i64> {
        self.fields.get(field).and_then(Value::as_i64)
    }

    pub(crate) fn value(&self, field: &str) -> &Value {
        self.fields.get(field).unwrap_or(&Value::Null)
    }
}

/// `args` that is not an object: a JSON string of one gets its own words.
fn args_not_object(args: &Value, example: &str) -> Invalid {
    let encoded = args
        .as_str()
        .is_some_and(|text| serde_json::from_str::<Option<Map<String, Value>>>(text).is_ok());
    if encoded {
        return invalid(
            "args is a JSON string; it must be an object.",
            fix_of(example, "Pass args as an object, not as a string."),
        );
    }
    invalid(
        "args must be an object.",
        fix_of(example, "Pass args as an object."),
    )
}

/// The shape step: `{action, args}`, an action this grant has. Then the field step.
pub(crate) fn decode(mut top: Map<String, Value>, set: ToolSet) -> Result<Decoded, Invalid> {
    let name = top
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let action = set.actions().find(|action| action.name == name);
    let example = match action {
        Some(action) => action.name,
        None => set
            .actions()
            .next()
            .map_or("step.finish", |first| first.name),
    };
    let stray = stray_keys(&top, |key| key == "action" || key == "args");
    if !stray.is_empty() {
        return Err(invalid(
            format!(
                "fields {} are at the top level; they belong under args.",
                stray.join(", ")
            ),
            fix_of(example, "Move them under args."),
        ));
    }
    let fields = match top.remove("args") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(fields)) => fields,
        Some(other) => return Err(args_not_object(&other, example)),
    };
    let Some(action) = action else {
        return Err(unknown_action(&name, set, example));
    };
    check_fields(action, &fields)?;
    Ok(Decoded { action, fields })
}

fn unknown_action(name: &str, set: ToolSet, example: &str) -> Invalid {
    if let Some((_, fix)) = REMOVED.iter().find(|(removed, _)| *removed == name) {
        return invalid(
            format!("{name} is no longer a state action."),
            (*fix).to_owned(),
        );
    }
    let message = if name.is_empty() {
        "action is missing.".to_owned()
    } else if ACTIONS.iter().any(|action| action.name == name) {
        format!("{name} is for the orchestrator. Ask it with message.send.")
    } else {
        format!("unknown action {name}.")
    };
    let names: Vec<&str> = set.actions().map(|action| action.name).collect();
    invalid(
        format!("{message} Actions: {}.", names.join(", ")),
        fix_of(example, "Pick one action."),
    )
}

/// `null` passes every kind, as it leaves a field unset.
fn kind_ok(kind: Kind, value: &Value) -> bool {
    if value.is_null() {
        return true;
    }
    match kind {
        Kind::Text => value.is_string(),
        Kind::Int => value.is_i64(),
        Kind::Bool => value.is_boolean(),
        Kind::Objects => value.as_array().is_some_and(|list| {
            list.iter()
                .all(|entry| entry.is_object() || entry.is_null())
        }),
    }
}

/// No stray field, every required one present, each of its kind.
fn check_fields(action: &Action, fields: &Map<String, Value>) -> Result<(), Invalid> {
    let name = action.name;
    let stray = stray_keys(fields, |key| {
        action.fields.iter().any(|field| field.name == key)
    });
    if !stray.is_empty() {
        return Err(invalid(
            format!("{name} has no field {}.", stray.join(", ")),
            fix_of(name, &format!("Use only the fields of {name}.")),
        ));
    }
    for field in action.fields {
        match fields.get(field.name) {
            None if field.required => {
                let message = format!("{name} needs {}.", field.name);
                let fix = fix_of(name, &message);
                return Err(invalid(message, fix));
            }
            Some(value) if !kind_ok(field.kind, value) => {
                let message = format!("{} has the wrong type.", field.name);
                let fix = fix_of(name, &message);
                return Err(invalid(message, fix));
            }
            _ => {}
        }
    }
    Ok(())
}
