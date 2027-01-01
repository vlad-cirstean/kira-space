//! Headless runs, their tools and the host texts.

use kira_wire::llmprompts::Kind;

use super::records::{
    CountVars, CreateTaskVars, FilesVars, HostOpsVars, MaxVars, NoVars, ResultVar, StatusVars,
};
use super::{BOTH, Entry, SPACE, arg, keyed, tool};
use crate::prompt::Prompt;

pub const HEADLESS_SPACE_SUFFIX: Prompt<NoVars> = Prompt::new("headless.space.suffix");
pub const HEADLESS_SPACE_FILES: Prompt<FilesVars> = Prompt::new("headless.space.files");
pub const HOST_OPS: Prompt<HostOpsVars> = Prompt::new("host.ops");
pub const HEADLESS_SCRIPT_REPORT_SUFFIX: Prompt<NoVars> =
    Prompt::new("headless.script.reportSuffix");
pub const HEADLESS_SPACE_INSTRUCTIONS: Prompt<NoVars> = Prompt::new("headless.space.instructions");
pub const HEADLESS_TOOL_FINISH_STEP: Prompt<NoVars> = Prompt::new("headless.tool.finish_step");
pub const HEADLESS_FINISH_STEP_ACK: Prompt<NoVars> = Prompt::new("headless.finishStep.ack");
pub const HEADLESS_TOOL_STATE: Prompt<NoVars> = Prompt::new("headless.tool.state");
pub const HEADLESS_TOOL_STATE_ACTION_OPERATION_CANCEL: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.operation.cancel");
pub const HEADLESS_TOOL_STATE_ACTION_STEP_FINISH: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.step.finish");
pub const HEADLESS_TOOL_STATE_ACTION_STEPS_SET: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.steps.set");
pub const HEADLESS_TOOL_STATE_ACTION_STEP_ENTER: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.step.enter");
pub const HEADLESS_TOOL_STATE_ACTION_STEP_DECIDE: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.step.decide");
pub const HEADLESS_TOOL_STATE_ACTION_STEP_GOTO: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.step.goto");
pub const HEADLESS_TOOL_STATE_ACTION_WORKFLOW_PICK: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.workflow.pick");
pub const HEADLESS_TOOL_STATE_ACTION_STATUS_SET: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.status.set");
pub const HEADLESS_TOOL_STATE_ACTION_NOTE_ADD: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.note.add");
pub const HEADLESS_TOOL_STATE_ACTION_AGENT_SPAWN: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.agent.spawn");
pub const HEADLESS_TOOL_STATE_ACTION_AGENT_READ: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.agent.read");
pub const HEADLESS_TOOL_STATE_ACTION_WORKTREE_PREPARE: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.worktree.prepare");
pub const HEADLESS_TOOL_STATE_ACTION_COMMENT_REPLY: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.comment.reply");
pub const HEADLESS_TOOL_STATE_ACTION_MESSAGE_SEND: Prompt<NoVars> =
    Prompt::new("headless.tool.state.action.message.send");
pub const HEADLESS_ARTIFACTS_HEADER: Prompt<NoVars> = Prompt::new("headless.artifacts.header");
pub const HEADLESS_ARTIFACTS_MORE: Prompt<CountVars> = Prompt::new("headless.artifacts.more");
pub const HEADLESS_ARTIFACTS_UNAVAILABLE: Prompt<NoVars> =
    Prompt::new("headless.artifacts.unavailable");
pub const HEADLESS_TOOL_CREATE_TASK: Prompt<CreateTaskVars> =
    Prompt::new("headless.tool.create_task");

pub(super) fn part1(to: &mut Vec<Entry>) {
    to.push(keyed(
        HEADLESS_SPACE_SUFFIX,
        Kind::SUFFIX,
        SPACE,
        r#"{{template "space.rule.gitLocal"}}
{{template "space.rule.gitBookkeeping"}}
{{template "space.rule.gitNetwork"}}"#,
        NoVars::default,
    ));
    to.push(keyed(HEADLESS_SPACE_FILES, Kind::FRAGMENT, SPACE, r#"{{template "space.rule.folder" .}}{{if .Draft}} Write your handover to {{.Draft}} before you finish.{{end}}{{if .Playbooks}} {{template "space.rule.playbooks" .}}{{end}}{{range $i, $p := .Proofs}}
{{if eq $i 0}}Proofs: {{else}}  {{end}}{{$p}}{{end}}{{if .Load}} {{.Load}}{{end}}"#, || FilesVars { folder: "/home/me/.kira-space/tasks/t1".into(), load: r#"Load the tools first: ToolSearch with query "select:mcp__kira-space__state"."#.into(), playbooks: "/home/me/.kira-space/config/workflows".into(), ..Default::default() }).requiring(&["space.rule.folder", "space.rule.playbooks"]));
    to.push(keyed(HOST_OPS, Kind::FRAGMENT, SPACE, r#"You run inside the Docker host "{{.Host}}", not on the user's machine.
Runs here, no network credentials: git commit, branch, diff, log, rebase; files under {{.Work}}.
Routed through the user's Kira desktop (prints each step, exits non-zero on failure):
  kira-git push [branch]   push your branch to origin
  kira-git pull            fetch origin and fast-forward this worktree
  kira-git fetch           fetch origin
  kira-git status          queued and finished routed ops
Plain git push and git pull have no credentials here and fail; use kira-git.
If the desktop is offline, kira-git queues the op, prints "desktop offline, queued as op <id>" and exits 75. Kira MCP and database tools answer "Kira desktop offline" until it returns."#, || HostOpsVars { host: "dev-box".into(), work: "/kira/work".into() }));
    to.push(keyed(HEADLESS_SCRIPT_REPORT_SUFFIX, Kind::SUFFIX, BOTH, r#"When finished, call finish_step (or state with action step.finish, when finish_step is not listed) with status "done" and a one-line reason. If you could not finish, use status "failed" and the reason. If you need a decision, use status "needs_input" and your question."#, NoVars::default));
    to.push(
        keyed(
            HEADLESS_SPACE_INSTRUCTIONS,
            Kind::INSTRUCTIONS,
            SPACE,
            r#"Kira tracks this task through the state tool and the task folder.
{{template "space.rule.finish"}}
{{template "space.rule.gitBookkeeping"}}
Read state.yaml task.note first when it is set.
Bad call: the reply's fix field holds the exact call to send."#,
            NoVars::default,
        )
        .requiring(&["space.rule.finish"]),
    );
    to.push(tool(
        HEADLESS_TOOL_FINISH_STEP,
        BOTH,
        "finish_step",
        "Report how this pipeline step ended. Call it exactly once, as the last action.",
        NoVars::default,
    ));
    to.push(arg(HEADLESS_TOOL_FINISH_STEP.id(), "status", BOTH, "How the step ended. {{range .Results}}{{.ID}} ({{if .OK}}ok{{else}}not ok{{end}}{{if .Description}}: {{.Description}}{{end}}). {{end}}needs_input when the user must decide.", || StatusVars { results: vec![ResultVar { id: "done".into(), ok: true, ..Default::default() }, ResultVar { id: "failed".into(), ..Default::default() }] }));
    to.push(arg(
        HEADLESS_TOOL_FINISH_STEP.id(),
        "reason",
        BOTH,
        "Why it failed, or what you need. Required for needs_input.",
        NoVars::default,
    ));
    to.push(keyed(
        HEADLESS_FINISH_STEP_ACK,
        Kind::TOOL_RESULT,
        BOTH,
        "Recorded. Stop now.",
        NoVars::default,
    ));
    to.push(tool(HEADLESS_TOOL_STATE, SPACE, "state", "Task state: pick action, its fields in args. Waits end within 10 minutes. Item status: done, pending, waiting, denied, failed or invalid (has fix).", NoVars::default));
    to.push(arg(
        HEADLESS_TOOL_STATE.id(),
        "action",
        SPACE,
        "Action name.",
        NoVars::default,
    ));
    to.push(arg(
        HEADLESS_TOOL_STATE.id(),
        "args",
        SPACE,
        "Action fields.",
        NoVars::default,
    ));
    to.push(tool(
        HEADLESS_TOOL_STATE_ACTION_OPERATION_CANCEL,
        SPACE,
        "operation.cancel",
        "operation.cancel: {opId}: stop an operation in state.yaml.",
        NoVars::default,
    ));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_STEP_FINISH, SPACE, "step.finish", "step.finish: {status, name?, reason?}: end your step: done, failed or skipped. name: other step.", NoVars::default));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_STEPS_SET, SPACE, "steps.set", "steps.set: {steps: [{name, goal?, onFail?, state?, reason?, steps?}]}: replace the list (yours: your step's substeps). Keep every entry; drop = skipped.", NoVars::default));
    to.push(tool(
        HEADLESS_TOOL_STATE_ACTION_STEP_ENTER,
        SPACE,
        "step.enter",
        "step.enter: {name}: the step you work on now.",
        NoVars::default,
    ));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_STEP_DECIDE, SPACE, "step.decide", "step.decide: {name, decision, reason?}: accept, sendBack, skip, or divergence (accept off playbook).", NoVars::default));
    to.push(tool(
        HEADLESS_TOOL_STATE_ACTION_STEP_GOTO,
        SPACE,
        "step.goto",
        "step.goto: {to, reason?}: move to any step, back or sideways.",
        NoVars::default,
    ));
    to.push(tool(
        HEADLESS_TOOL_STATE_ACTION_WORKFLOW_PICK,
        SPACE,
        "workflow.pick",
        "workflow.pick: {workflow, reason?}: the playbook you follow; not looked up.",
        NoVars::default,
    ));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_STATUS_SET, SPACE, "status.set", "status.set: {text, reason?}: the task's one status on its card. Max 20 characters, longer fails; empty clears. Words with a fixed meaning: review (work is ready for the user to look at), question (you asked the user and need the answer), approval (the user must allow your next action), blocked (you cannot go on without help), ready to merge (reviewed, the user merges). Else any short text. Change or clear it when it stops being true.", NoVars::default));
    to.push(tool(
        HEADLESS_TOOL_STATE_ACTION_NOTE_ADD,
        SPACE,
        "note.add",
        "note.add: {text}: add a task note the user sees.",
        NoVars::default,
    ));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_AGENT_SPAWN, SPACE, "agent.spawn", "agent.spawn: {name, prompt, repo?, worktree?, provider?, model?, effort?}: start a named agent; default your worktree, a new repo is added. prompt must stand alone: the agent sees none of this conversation.", NoVars::default));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_AGENT_READ, SPACE, "agent.read", "agent.read: {name, limit?}: an agent's state, handover and last message. name: agent, orchestrator, parent or child:<id>.", NoVars::default));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_WORKTREE_PREPARE, SPACE, "worktree.prepare", "worktree.prepare: {repo?}: give each repo row its worktree and run its prepare script; state.yaml repos[].prepare shows the result.", NoVars::default));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_COMMENT_REPLY, SPACE, "comment.reply", "comment.reply: {id, text, resolve?}: answer one review comment under its id. resolve: true when the change is made or the question is answered; leave it out when the user must decide.", NoVars::default));
    to.push(tool(HEADLESS_TOOL_STATE_ACTION_MESSAGE_SEND, SPACE, "message.send", "message.send: {to, text, branch?}: to orchestrator, user, an agent name of this task, or (orchestrators) parent or child:<id>; an idle agent gets it now, a busy one at its turn end. branch (to user) asks a review.", NoVars::default));
    to.push(keyed(
        HEADLESS_ARTIFACTS_HEADER,
        Kind::TOOL_RESULT,
        SPACE,
        "Every artifact of this task. Name them in your final message to the user.",
        NoVars::default,
    ));
    to.push(keyed(
        HEADLESS_ARTIFACTS_MORE,
        Kind::TOOL_RESULT,
        SPACE,
        "{{.Count}} more artifacts not shown.",
        || CountVars { count: 1 },
    ));
    to.push(keyed(
        HEADLESS_ARTIFACTS_UNAVAILABLE,
        Kind::TOOL_RESULT,
        SPACE,
        "Artifacts could not be listed.",
        NoVars::default,
    ));
    to.push(tool(HEADLESS_TOOL_CREATE_TASK, SPACE, "create_task", "{{if .Confirm}}Ask the user to approve a new child task; waits for the answer, so ask for what you need in one call.{{else}}Create a child task. It is created at once; the user can undo it.{{end}} The brief is the child's first handover. Child tasks cannot create tasks. Outcome: created, denied, timeout or failed. Read children in state.yaml (chain) and their folders; you get a message when a child finishes.", CreateTaskVars::default));
    to.push(arg(
        HEADLESS_TOOL_CREATE_TASK.id(),
        "title",
        SPACE,
        "Child task title, 1 to 200 characters.",
        NoVars::default,
    ));
    to.push(arg(
        HEADLESS_TOOL_CREATE_TASK.id(),
        "workflow",
        SPACE,
        "Playbook id or name; recorded, not looked up.",
        NoVars::default,
    ));
    to.push(arg(
        HEADLESS_TOOL_CREATE_TASK.id(),
        "repos",
        SPACE,
        "Repos of the child, 0 to {{.Max}}. Each gets a branch slot the child names later.",
        || MaxVars { max: 10 },
    ));
    to.push(arg(
        HEADLESS_TOOL_CREATE_TASK.id(),
        "repos.repo",
        SPACE,
        "Repo: nickname, name or code repo id, from state.yaml.",
        NoVars::default,
    ));
    to.push(arg(
        HEADLESS_TOOL_CREATE_TASK.id(),
        "repos.base",
        SPACE,
        "Ref the child's branch starts from, such as main. Default: the repo's default branch.",
        NoVars::default,
    ));
    to.push(arg(HEADLESS_TOOL_CREATE_TASK.id(), "brief", SPACE, "What the child must do, what it needs to know and what to hand back. Markdown, at most {{.Max}} bytes.", || MaxVars { max: 16384 }));
}
