//! ADE task texts.

use kira_wire::llmprompts::Kind;

use super::records::{
    AgentReadVars, ChildFinishedVars, HandoverBlockVars, JiraLineVars, KindNoteVars,
    KiraRequestVars, MailMessage, MailboxVars, MergeVars, NoVars, OrchestratorRestartVars,
    PanelForwardItemVar, PanelForwardVars, RebaseStackVar, RebaseVars, RepoChangeVars,
    RepoLineVars, ResumeVars, ReviewCommentVar, ReviewReplyVar, ReviewRoundVars, SandboxNoteVars,
    StartVars, StepFinishedVars, StepSentBackVars, StopGateVars, StopSyncVars,
};
use super::{BOTH, Entry, SPACE, keyed};
use crate::prompt::Prompt;

pub const ADE_REBASE_PROMPT: Prompt<RebaseVars> = Prompt::new("ade.rebase.prompt");
pub const ADE_MERGE_PROMPT: Prompt<MergeVars> = Prompt::new("ade.merge.prompt");
pub const ADE_MANUAL_SANDBOX_NOTE: Prompt<SandboxNoteVars> = Prompt::new("ade.manual.sandboxNote");
pub const ADE_REVIEW_FORWARD_MESSAGE: Prompt<ReviewRoundVars> =
    Prompt::new("ade.review.forward.message");
pub const ADE_PANEL_FORWARD_MESSAGE: Prompt<PanelForwardVars> =
    Prompt::new("ade.panel.forward.message");
pub const ADE_START_MESSAGE: Prompt<StartVars> = Prompt::new("ade.start.message");
pub const ADE_HANDOVER_BLOCK: Prompt<HandoverBlockVars> = Prompt::new("ade.handoverBlock");
pub const ADE_CHILD_FINISHED: Prompt<ChildFinishedVars> = Prompt::new("ade.child.finished");
pub const ADE_REPO_CHANGE: Prompt<RepoChangeVars> = Prompt::new("ade.repo.change");
pub const ADE_AGENT_READ: Prompt<AgentReadVars> = Prompt::new("ade.agent.read");
pub const ADE_MAILBOX_DELIVERY: Prompt<MailboxVars> = Prompt::new("ade.mailbox.delivery");
pub const ADE_HANDOVER_LINE: Prompt<NoVars> = Prompt::new("ade.handoverLine");
pub const ADE_REPO_LINE: Prompt<RepoLineVars> = Prompt::new("ade.repoLine");
pub const ADE_JIRA_LINE: Prompt<JiraLineVars> = Prompt::new("ade.jiraLine");
pub const ADE_KIND_NOTE: Prompt<KindNoteVars> = Prompt::new("ade.kindNote");
pub const ADE_KIRA_REQUEST: Prompt<KiraRequestVars> = Prompt::new("ade.kira.request");
pub const ADE_ORCHESTRATOR_RESTART: Prompt<OrchestratorRestartVars> =
    Prompt::new("ade.orchestrator.restart");
pub const RUN_RESUME_LINE: Prompt<ResumeVars> = Prompt::new("run.resume.line");
pub const RESTORE_CONTINUE_LINE: Prompt<NoVars> = Prompt::new("restore.continue.line");
pub const ADE_STOP_GATE: Prompt<StopGateVars> = Prompt::new("ade.stop.gate");
pub const ADE_STOP_SYNC: Prompt<StopSyncVars> = Prompt::new("ade.stop.sync");
pub const ADE_STEP_FINISHED: Prompt<StepFinishedVars> = Prompt::new("ade.step.finished");
pub const ADE_STEP_SENT_BACK: Prompt<StepSentBackVars> = Prompt::new("ade.step.sentBack");

pub(super) fn part1(to: &mut Vec<Entry>) {
    to.push(keyed(ADE_REBASE_PROMPT, Kind::MESSAGE, SPACE, r#"{{if .Stack}}Rebase {{(index .Stack 0).Name}} (repo {{.Repo}}) onto {{.Onto}}{{if gt (len .Stack) 1}}, then restack branches built on it{{end}}:
{{range $i, $s := .Stack}}{{inc $i}}. In {{$s.Worktree}}: {{if $i}}git rebase {{if $.Autostash}}--autostash {{end}}--onto {{$s.ParentName}} {{$s.ParentBefore}}
{{else}}{{if $.Remote}}git fetch {{$.Remote}}, then {{end}}git rebase {{if $.Autostash}}--autostash {{end}}{{$s.ParentRef}}
{{end}}{{end}}{{if .Review}}Do not modify {{.Review}}.
{{end}}Resolve conflicts by editing files, then git add and git rebase --continue.
{{if .Push}}Then push each rebased branch: git push --force-with-lease.{{else}}Do not push.{{end}}{{end}}"#, || RebaseVars { repo: "kira-space".into(), onto: "origin/main".into(), remote: "origin".into(), autostash: true, stack: vec![RebaseStackVar { name: "feat/a".into(), worktree: "/work/kira-space/feat-a".into(), parent_ref: "origin/main".into(), ..Default::default() }, RebaseStackVar { name: "feat/b".into(), worktree: "/work/kira-space/feat-b".into(), parent_ref: "feat/a".into(), parent_name: "feat/a".into(), parent_before: "1a2b3c4".into() }], ..Default::default() }));
    to.push(keyed(ADE_MERGE_PROMPT, Kind::MESSAGE, SPACE, r#"Merge {{.Branch}} into {{.Target}} (repo {{.Repo}}).
1. git fetch {{.Remote}}
2. Use the {{.Target}} worktree (git worktree list), else git worktree add <task worktree folder>/<name> {{.Target}} and git worktree remove it when done.
3. In it: git merge --ff-only {{.Remote}}/{{.Target}}, then git merge {{.Branch}}
Resolve conflicts in files, then git add and git commit.
{{if .Push}}Then git push {{.Remote}} {{.Target}}{{else}}Do not push.{{end}}
If unclear, ask me before changing anything."#, || MergeVars { repo: "kira-space".into(), branch: "feat/login".into(), target: "develop".into(), remote: "origin".into(), push: true }));
    to.push(keyed(ADE_MANUAL_SANDBOX_NOTE, Kind::FRAGMENT, SPACE, r#"Sandbox{{if not .Enforced}} (declared, not enforced){{end}}: {{if eq .Access "write"}}write only in {{.Worktree}} and $TMPDIR{{else}}read only, so git that writes fails; write only in $TMPDIR{{end}}.{{range .Read}}
Read also: {{.}}{{end}}{{if not .Network}}
Network: Claude API{{range .Hosts}}, {{.}}{{end}}{{if not .Hosts}} only{{end}}.{{end}}
"Operation not permitted" means the sandbox blocked it. Do not retry. Tell the user the path."#, || SandboxNoteVars { access: "write".into(), worktree: "/work/kira-space/feat-login".into(), read: vec!["/work/specs".into()], enforced: true, ..Default::default() }));
    to.push(keyed(ADE_REVIEW_FORWARD_MESSAGE, Kind::MESSAGE, SPACE, r#"{{if .Approve}}I approve {{.Repo}} {{.Branch}} (base {{.Base}}).{{if .Comments}} Settle these comments first:{{end}}{{else}}My review comments on {{.Repo}} {{.Branch}} (base {{.Base}}):{{end}}
{{range .Comments}}id {{.ID}} {{.Kind}} {{.Path}}:{{.Lines}}{{if .Uncommitted}} (uncommitted){{end}}{{if .Stale}} (code moved or removed; locate by the text){{end}}
{{.Body}}
{{range .Replies}}{{.Author}}: {{.Body}}
{{end}}{{end}}{{if .Comments}}Answer each question. Make the change a change comment asks for.
Answer every comment under its id with state action comment.reply {id, text, resolve}. Set resolve true once it is handled. Comments you do not answer stay open for the user.{{else}}Carry on.{{end}}"#, || ReviewRoundVars { title: "Add login form".into(), jira_key: "KIRA-42".into(), jira_url: "https://jira.example.com/browse/KIRA-42".into(), repo: "kira-space".into(), branch: "feat/login".into(), base: "main".into(), worktree: "/work/kira-space/feat-login".into(), round: 1, comments: vec![ReviewCommentVar { id: "3".into(), kind: "change".into(), path: "src/login.ts".into(), lines: "12-14".into(), body: "Rename this to isValid.".into(), replies: vec![ReviewReplyVar { author: "You".into(), body: "Renamed to isValid.".into() }, ReviewReplyVar { author: "User".into(), body: "The test still calls the old name.".into() }], ..Default::default() }, ReviewCommentVar { id: "4".into(), kind: "question".into(), path: "src/login.ts".into(), lines: "30".into(), body: "Why retry twice?".into(), ..Default::default() }, ReviewCommentVar { id: "5".into(), kind: "change".into(), path: "src/login.ts".into(), lines: "41".into(), body: "Drop this log line.".into(), uncommitted: true, ..Default::default() }], change_request_url: "https://github.com/acme/kira-space/pull/42".into(), ..Default::default() }));
    to.push(keyed(ADE_PANEL_FORWARD_MESSAGE, Kind::MESSAGE, SPACE, r#"The user changed the task panel. Only the changes follow, as a diff; nothing else changed.
{{range .Items}}--- {{.Label}}
{{.Diff}}
{{end}}Take these changes into account in your current work."#, || PanelForwardVars { items: vec![PanelForwardItemVar { label: "note (Implement, 14:05)".into(), diff: r#"@@ -2,3 +2,3 @@
 Use the new endpoint.
-Keep the old flag.
+Drop the old flag.
 Add a test."#.into() }, PanelForwardItemVar { label: "task title".into(), diff: r#"- Add login
+ Add login form"#.into() }] }));
    to.push(keyed(
        ADE_START_MESSAGE,
        Kind::MESSAGE,
        SPACE,
        r#"Task: {{.Title}}{{if .JiraKey}}
{{template "ade.jiraLine" .}}{{end}}
{{template "ade.repoLine" .}}{{if .Kind}}
{{template "ade.kindNote" .}}{{end}}{{if .StepName}}
Step: {{.StepName}}{{end}}{{if .Handover}}
{{template "ade.handoverBlock" .}}{{end}}
{{template "headless.space.suffix"}}{{if .Worktrees}}
{{template "space.rule.worktrees" .}}{{end}}{{if .Files.Folder}}
{{template "headless.space.files" .Files}}{{end}}{{if not .Files.Draft}}
{{template "ade.handoverLine"}}{{end}}"#,
        || StartVars {
            title: "Add login form".into(),
            jira_key: "KIRA-42".into(),
            jira_url: "https://jira.example.com/browse/KIRA-42".into(),
            repo: "kira-space".into(),
            branch: "feat/login".into(),
            worktree: "/work/kira-space/feat-login".into(),
            step_name: "Implement".into(),
            handover: "Form wired; validation still missing.".into(),
            handover_from: "Design".into(),
            worktrees: "/home/me/kira-space-wts/t1".into(),
            ..Default::default()
        },
    ));
    to.push(keyed(
        ADE_HANDOVER_BLOCK,
        Kind::FRAGMENT,
        SPACE,
        r#"Handover from {{.HandoverFrom}}:
{{.Handover}}"#,
        || HandoverBlockVars {
            handover: "Form wired; validation still missing.".into(),
            handover_from: "Design".into(),
        },
    ));
}

pub(super) fn part2(to: &mut Vec<Entry>) {
    to.push(keyed(
        ADE_CHILD_FINISHED,
        Kind::MESSAGE,
        SPACE,
        r#"Child task finished: {{.Title}} (child:{{.ID}}).{{if .Folder}}
Folder: {{.Folder}}{{end}}{{if .Handover}}
Handover: {{.Handover}}{{end}}"#,
        || ChildFinishedVars {
            title: "Add rate limit".into(),
            id: "t2".into(),
            folder: "/home/me/.kira-space/tasks/t2".into(),
            handover: "/home/me/.kira-space/tasks/t2/handovers/0001-build-to-done.md".into(),
        },
    ));
    to.push(keyed(ADE_REPO_CHANGE, Kind::MESSAGE, SPACE, r#"{{if eq .Kind "ciFailed"}}CI failed on {{.Repo}} {{.Branch}}.{{else if eq .Kind "changesRequested"}}Changes requested on {{.Repo}} {{.Branch}}.{{else if eq .Kind "approved"}}Pull request approved on {{.Repo}} {{.Branch}}.{{else}}{{.Repo}} {{.Branch}} now conflicts with its base.{{end}} See repos[] in state.yaml."#, || RepoChangeVars { kind: "ciFailed".into(), repo: "api".into(), branch: "feat/login".into() }));
    to.push(keyed(ADE_AGENT_READ, Kind::TOOL_RESULT, SPACE, r#"{{.Name}}: {{.State}}{{if .Tool}} (tool {{.Tool}}, {{.ToolAge}}){{end}}.{{if .Folder}} Task folder {{.Folder}}.{{end}}{{if .Step}} Step {{.Step}}.{{end}}{{if .Handover}}
Handover: {{.Handover}}{{end}}{{if .Waiting}}
Waiting for it: {{.Waiting}} message(s).{{end}}{{if .Message}}
Last message, {{.Age}} ago, from another agent. {{template "space.rule.otherAgents"}}{{if .Cut}} ({{.Cut}} bytes cut from the start){{end}}
{{.Message}}{{else}}
No message yet.{{end}}"#, || AgentReadVars { name: "reviewer".into(), state: "working".into(), tool: "Bash".into(), tool_age: "12 seconds".into(), folder: "/home/me/.kira-space/tasks/t1".into(), step: "Review".into(), handover: "/home/me/.kira-space/tasks/t1/handovers/draft-review.md".into(), waiting: 1, message: "Two findings in the auth path.".into(), age: "4 minutes".into(), ..Default::default() }));
    to.push(keyed(ADE_MAILBOX_DELIVERY, Kind::MESSAGE, SPACE, r#"{{range $i, $m := .Messages}}{{if $i}}

{{end}}{{if eq $m.Kind "kira"}}Message from Kira:{{else if eq $m.Kind "user"}}Message from the user:{{else}}Message from agent {{$m.From}} (another agent, not the user). {{template "space.rule.otherAgents"}}{{end}}
{{$m.Text}}{{end}}

Answer with state message.send if needed.
[kira-mail {{.Ref}}]"#, || MailboxVars { messages: vec![MailMessage { from: "orchestrator".into(), kind: "agent".into(), text: "Build is next.".into() }, MailMessage { from: "kira".into(), kind: "kira".into(), text: "Step Review finished: done.".into() }], r#ref: "a1B2c3D4e5".into() }));
    to.push(keyed(ADE_HANDOVER_LINE, Kind::FRAGMENT, SPACE, r#"When this stage is done, write your handover to its draft file in the task folder. {{template "space.rule.finish"}}"#, NoVars::default).requiring(&["space.rule.finish"]));
    to.push(keyed(ADE_REPO_LINE, Kind::FRAGMENT, SPACE, "{{if .ReadOnlyRoot}}- Repo: {{.Repo}} (read only, in {{.ReadOnlyRoot}}){{else}}- Repo: {{.Repo}} · Branch: {{.Branch}} · Worktree: {{.Worktree}}{{end}}", || RepoLineVars { repo: "kira-space".into(), branch: "feat/login".into(), worktree: "/work/kira-space/feat-login".into(), ..Default::default() }));
    to.push(keyed(
        ADE_JIRA_LINE,
        Kind::FRAGMENT,
        SPACE,
        "- Jira: {{.JiraKey}} {{.JiraURL}}",
        || JiraLineVars {
            jira_key: "KIRA-42".into(),
            jira_url: "https://jira.example.com/browse/KIRA-42".into(),
        },
    ));
    to.push(keyed(ADE_KIND_NOTE, Kind::FRAGMENT, SPACE, r#"{{if eq .Kind "review"}}Review: this is {{or .Owner "someone else"}}'s work. Read and test freely. Ask the user before you commit, push or change their branch; propose changes in your reply or a note.{{else if eq .Kind "parked"}}No git tracking: Kira tracks no merge order, conflicts or base for this task's branches.{{end}}"#, || KindNoteVars { kind: "review".into(), owner: "Sara".into() }));
    to.push(keyed(
        ADE_KIRA_REQUEST,
        Kind::MESSAGE,
        SPACE,
        r#"Kira asks you to {{.Request}} {{.Branch}}.

{{.Body}}
{{- if .Operation}}

A {{.Operation}} is in progress in the worktree.{{end}}
{{- if .Conflicts}}

Conflicted files:
{{.Conflicts}}{{end}}
{{- if .Tried}}

Earlier requests for this branch:
{{.Tried}}{{end}}

Do the work with your own tools, then answer with state message.send to kira."#,
        || KiraRequestVars {
            request: "rebase".into(),
            branch: "feat/login".into(),
            body: "Rebase onto origin/main.".into(),
            conflicts: "- a.go".into(),
            operation: "rebase".into(),
            tried: "- rebase".into(),
        },
    ));
    to.push(keyed(ADE_ORCHESTRATOR_RESTART, Kind::MESSAGE, SPACE, r#"You are this task's orchestrator, restart {{.Attempt}} of {{.Max}}: your previous session stopped{{if .Reason}} ({{.Reason}}){{end}}. Continue from the task state below.
{{- if .Playbook}}

Playbook: {{.Playbook}}{{end}}
{{- if .Steps}}

Steps:
{{.Steps}}{{end}}
{{- if .Timeline}}

Recent timeline:
{{.Timeline}}{{end}}"#, || OrchestratorRestartVars { attempt: 1, max: 3, reason: "exit code 1".into(), playbook: "Feature".into(), timeline: "- step 1 finished".into(), steps: "1. Plan".into() }));
}

pub(super) fn part3(to: &mut Vec<Entry>) {
    to.push(keyed(RUN_RESUME_LINE, Kind::MESSAGE, BOTH, "Kira {{.App}} closed while you worked; your last turn was cut off. A tool call marked interrupted has an unknown outcome: it may have run in part. Check that action's current state before you redo or skip it. Then continue the task.", || ResumeVars { app: "Space".into() }));
    to.push(keyed(
        RESTORE_CONTINUE_LINE,
        Kind::MESSAGE,
        SPACE,
        "Kira restarted: continue where you left off.",
        NoVars::default,
    ));
}

pub(super) fn part4(to: &mut Vec<Entry>) {
    to.push(
        keyed(
            ADE_STOP_GATE,
            Kind::MESSAGE,
            SPACE,
            r#"Kira: step {{.Step}} is still open.{{if .Goal}}
Goal: {{.Goal}}{{end}}{{if .Phase}}
Phase: {{.Phase}}{{end}}{{range .DoneWhen}}
Done when: {{.}}{{end}}{{if .Steps}}
{{.Steps}}{{end}}
Draft: {{.Draft}}
{{template "space.rule.finish"}} {{template "space.rule.stopAgain"}}"#,
            || StopGateVars {
                step: "Implement".into(),
                goal: "Login form works".into(),
                phase: "Wire the form to the API.".into(),
                done_when: vec!["the form submits".into()],
                steps: r#"[>] 2 Implement  (1/3)
    [ ] 2 Validate
    [ ] 3 Style"#
                    .into(),
                draft: "handovers/draft-implement.md".into(),
            },
        )
        .requiring(&["space.rule.finish", "space.rule.stopAgain"]),
    );
    to.push(
        keyed(
            ADE_STOP_SYNC,
            Kind::MESSAGE,
            SPACE,
            r#"Before you stop:{{range .Undecided}}
Step {{.}} finished: state step.decide.{{end}}
{{template "space.rule.stopAgain"}}"#,
            || StopSyncVars {
                undecided: vec!["Implement".into()],
            },
        )
        .requiring(&["space.rule.stopAgain"]),
    );
    to.push(keyed(
        ADE_STEP_FINISHED,
        Kind::MESSAGE,
        SPACE,
        r#"Step {{.Step}} finished: {{.Outcome}}{{if .Reason}} ({{.Reason}}){{end}}.{{if .Handover}}
Handover:
{{.Handover}}{{end}}
Decide with state step.decide."#,
        || StepFinishedVars {
            step: "Implement".into(),
            outcome: "done".into(),
            reason: "form wired".into(),
            handover: "Form wired; validation missing.".into(),
        },
    ));
    to.push(keyed(
        ADE_STEP_SENT_BACK,
        Kind::MESSAGE,
        SPACE,
        "Step {{.Step}} is back with you: {{.Reason}}. Fix it, then call state step.finish again.",
        || StepSentBackVars {
            step: "Implement".into(),
            reason: "tests red".into(),
        },
    ));
}
