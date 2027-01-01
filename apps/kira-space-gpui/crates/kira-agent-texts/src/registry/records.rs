//! The variables of every text. A field is `rust name: type = template name, JSON name`.

use crate::vars::vars;

/// Who sent a mailbox message, [`MailMessage::kind`].
pub const MAIL_FROM_AGENT: &str = "agent";
pub const MAIL_FROM_KIRA: &str = "kira";
pub const MAIL_FROM_USER: &str = "user";

vars! {
    CountVars {
        count: i64 = "Count", "count";
    }
    MaxVars {
        max: i64 = "Max", "max";
    }
    LimitVars {
        default: i64 = "Default", "default";
        max: i64 = "Max", "max";
    }
    ExecVars {
        grammar: String = "Grammar", "grammar", required;
        /// Caps is the time cap of each CLI, from the registry.
        caps: String = "Caps", "caps", required;
    }
    /// SandboxNoteVars fills the sandbox note; Tools is true when the Kira git tools replace
    /// blocked shell git.
    SandboxNoteVars {
        access: String = "Access", "access";
        worktree: String = "Worktree", "worktree";
        #[serde(deserialize_with = "kira_wire::null_default")]
        read: Vec<String> = "Read", "read";
        network: bool = "Network", "network";
        /// Hosts are the owner's allowlist beside the model API, set when Network is false.
        #[serde(deserialize_with = "kira_wire::null_default")]
        hosts: Vec<String> = "Hosts", "hosts";
        enforced: bool = "Enforced", "enforced";
        tools: bool = "Tools", "tools";
    }
    /// HostOpsVars fills the host ops fragment: the host's name and its work volume.
    HostOpsVars {
        host: String = "Host", "host";
        work: String = "Work", "work";
    }
    ResultVar {
        id: String = "ID", "id";
        description: String = "Description", "description";
        ok: bool = "OK", "ok";
    }
    StatusVars {
        #[serde(deserialize_with = "kira_wire::null_default")]
        results: Vec<ResultVar> = "Results", "results", required;
    }
    RebaseStackVar {
        name: String = "Name", "name";
        worktree: String = "Worktree", "worktree";
        parent_ref: String = "ParentRef", "parentRef";
        parent_name: String = "ParentName", "parentName";
        parent_before: String = "ParentBefore", "parentBefore";
    }
    /// RebaseVars fills the rebase prompt; the caller sends none for an empty stack.
    RebaseVars {
        repo: String = "Repo", "repo";
        onto: String = "Onto", "onto", required;
        remote: String = "Remote", "remote";
        review: String = "Review", "review";
        autostash: bool = "Autostash", "autostash";
        push: bool = "Push", "push";
        #[serde(deserialize_with = "kira_wire::null_default")]
        stack: Vec<RebaseStackVar> = "Stack", "stack", required;
    }
    /// MergeVars fills the merge prompt: Branch merges into Target; Push asks for the push.
    MergeVars {
        repo: String = "Repo", "repo";
        branch: String = "Branch", "branch", required;
        target: String = "Target", "target", required;
        remote: String = "Remote", "remote", required;
        push: bool = "Push", "push";
    }
    /// RepoLineVars is one repository of a launch message; ReadOnlyRoot makes it read-only.
    RepoLineVars {
        repo: String = "Repo", "repo";
        branch: String = "Branch", "branch";
        worktree: String = "Worktree", "worktree";
        base: String = "Base", "base";
        read_only_root: String = "ReadOnlyRoot", "readOnlyRoot";
        /// ChangeRequestURL is the branch's pull or merge request link, in review messages only.
        change_request_url: String = "ChangeRequestURL", "changeRequestURL";
    }
    HandoverBlockVars {
        handover: String = "Handover", "handover";
        handover_from: String = "HandoverFrom", "handoverFrom";
    }
    JiraLineVars {
        jira_key: String = "JiraKey", "jiraKey";
        jira_url: String = "JiraURL", "jiraURL";
    }
    /// FilesVars fills the task-files fragment; a zero value drops it (a board with no files root).
    FilesVars {
        folder: String = "Folder", "folder";
        /// Draft is the step's handover draft path, set only while the step's route continues.
        draft: String = "Draft", "draft";
        load: String = "Load", "load";
        /// Proofs are the task's proofs, one index line each, at most 5.
        #[serde(deserialize_with = "kira_wire::null_default")]
        proofs: Vec<String> = "Proofs", "proofs";
        /// Playbooks is the playbooks folder, set only for an orchestrator.
        playbooks: String = "Playbooks", "playbooks";
    }
    /// PlaybooksVars fills the playbooks rule.
    PlaybooksVars {
        playbooks: String = "Playbooks", "playbooks";
    }
    /// FolderVars fills the task folder rule; any vars with a Folder field fit.
    FolderVars {
        folder: String = "Folder", "folder";
    }
    /// StopGateVars fills the reminder a step session gets when it stops with its step open.
    StopGateVars {
        step: String = "Step", "step";
        goal: String = "Goal", "goal";
        /// Phase is the picked playbook's phase of this step, DoneWhen its "Done when:" lines.
        phase: String = "Phase", "phase";
        #[serde(deserialize_with = "kira_wire::null_default")]
        done_when: Vec<String> = "DoneWhen", "doneWhen";
        /// Steps is the step's block of the canonical step text, with its open substeps.
        steps: String = "Steps", "steps";
        /// Draft is the handover draft path.
        draft: String = "Draft", "draft";
    }
    /// StopSyncVars fills the reminder the orchestrator gets when it stops with Kira state out of
    /// sync.
    StopSyncVars {
        /// Undecided names the steps whose delivered finish has no decision.
        #[serde(deserialize_with = "kira_wire::null_default")]
        undecided: Vec<String> = "Undecided", "undecided";
    }
    /// StepSentBackVars fills the line a step session gets when the orchestrator sends its step
    /// back.
    StepSentBackVars {
        step: String = "Step", "step";
        reason: String = "Reason", "reason", required;
    }
    /// StepFinishedVars fills the message the orchestrator gets when a step session finishes.
    StepFinishedVars {
        step: String = "Step", "step";
        outcome: String = "Outcome", "outcome";
        reason: String = "Reason", "reason";
        /// Handover is the step's draft text, "" when none.
        handover: String = "Handover", "handover";
    }
    /// ReminderVars fills the post-compaction reminder.
    ReminderVars {
        folder: String = "Folder", "folder";
        /// Worktrees is the task's worktree folder; empty for a Docker host task.
        worktrees: String = "Worktrees", "worktrees";
        /// Steps is the live step list; empty when the task has none.
        steps: String = "Steps", "steps";
        /// Orchestrator adds the playbooks and agent.spawn line; Playbooks is the playbooks folder.
        orchestrator: bool = "Orchestrator", "orchestrator";
        playbooks: String = "Playbooks", "playbooks";
        /// Kind is "review" or "parked" when a kind note applies, else empty. Owner: a review's
        /// author.
        kind: String = "Kind", "kind";
        owner: String = "Owner", "owner";
    }
    /// BriefVars fills the session start brief.
    BriefVars {
        title: String = "Title", "title";
        /// Kind is "review" or "parked" when a kind note applies, else empty. Owner: a review's
        /// author.
        kind: String = "Kind", "kind";
        owner: String = "Owner", "owner";
        /// Name is a spawned agent's name; empty for the orchestrator.
        name: String = "Name", "name";
        /// Repo is the session's branch row; empty when it has none, then Cwd says where it works.
        repo: RepoLineVars = "Repo", "repo";
        cwd: String = "Cwd", "cwd";
        step: String = "Step", "step";
        goal: String = "Goal", "goal";
        /// ParentTitle and ParentFolder are set for a child task.
        parent_title: String = "ParentTitle", "parentTitle";
        parent_folder: String = "ParentFolder", "parentFolder";
        folder: String = "Folder", "folder";
        /// Worktrees is the task's worktree folder; empty for a Docker host task.
        worktrees: String = "Worktrees", "worktrees";
        /// Draft is the step's handover draft path, empty with no step.
        draft: String = "Draft", "draft";
        /// Playbooks is the playbooks folder, set only for an orchestrator.
        playbooks: String = "Playbooks", "playbooks";
    }
    /// CreateTaskVars fills the create_task description: Confirm when a creation waits for the
    /// user.
    CreateTaskVars {
        confirm: bool = "Confirm", "confirm";
    }
    KindNoteVars {
        kind: String = "Kind", "kind";
        owner: String = "Owner", "owner";
    }
    /// StartVars fills the Start message; StepName is empty when the workflow has no open step.
    StartVars {
        title: String = "Title", "title";
        jira_key: String = "JiraKey", "jiraKey";
        jira_url: String = "JiraURL", "jiraURL";
        repo: String = "Repo", "repo";
        branch: String = "Branch", "branch";
        worktree: String = "Worktree", "worktree";
        read_only_root: String = "ReadOnlyRoot", "readOnlyRoot";
        step_name: String = "StepName", "stepName";
        handover: String = "Handover", "handover";
        handover_from: String = "HandoverFrom", "handoverFrom";
        files: FilesVars = "Files", "files";
        /// Worktrees is the task's worktree folder; empty for a Docker host task.
        worktrees: String = "Worktrees", "worktrees";
        /// Kind is "review" or "parked" when a kind note applies, else empty. Owner: a review's
        /// author.
        kind: String = "Kind", "kind";
        owner: String = "Owner", "owner";
    }
    KiraRequestVars {
        request: String = "Request", "request", required;
        branch: String = "Branch", "branch", required;
        body: String = "Body", "body";
        conflicts: String = "Conflicts", "conflicts";
        operation: String = "Operation", "operation";
        tried: String = "Tried", "tried";
    }
    OrchestratorRestartVars {
        attempt: i64 = "Attempt", "attempt", required;
        max: i64 = "Max", "max", required;
        reason: String = "Reason", "reason";
        playbook: String = "Playbook", "playbook";
        timeline: String = "Timeline", "timeline";
        steps: String = "Steps", "steps";
    }
    ReviewCommentVar {
        id: String = "ID", "id";
        kind: String = "Kind", "kind";
        path: String = "Path", "path";
        lines: String = "Lines", "lines";
        body: String = "Body", "body";
        /// Uncommitted marks a comment written against worktree content no commit holds yet.
        uncommitted: bool = "Uncommitted", "uncommitted";
        /// Stale marks lines no longer found in the code (rebased away or deleted): Lines are where
        /// the
        /// comment was written.
        stale: bool = "Stale", "stale";
        /// Replies are the thread so far, oldest first.
        #[serde(deserialize_with = "kira_wire::null_default")]
        replies: Vec<ReviewReplyVar> = "Replies", "replies";
    }
    /// ReviewReplyVar is one reply of a thread; Author reads from the agent's side: You or User.
    ReviewReplyVar {
        author: String = "Author", "author";
        body: String = "Body", "body";
    }
    ReviewRoundVars {
        title: String = "Title", "title";
        jira_key: String = "JiraKey", "jiraKey";
        jira_url: String = "JiraURL", "jiraURL";
        repo: String = "Repo", "repo";
        branch: String = "Branch", "branch";
        base: String = "Base", "base";
        worktree: String = "Worktree", "worktree";
        round: i64 = "Round", "round";
        #[serde(deserialize_with = "kira_wire::null_default")]
        comments: Vec<ReviewCommentVar> = "Comments", "comments";
        /// ChangeRequestURL is the branch's pull or merge request link, in the round message only.
        change_request_url: String = "ChangeRequestURL", "changeRequestURL";
        /// Approve marks the forward message of an approval; its comments may be none.
        approve: bool = "Approve", "approve";
    }
    PanelForwardItemVar {
        label: String = "Label", "label";
        diff: String = "Diff", "diff";
    }
    PanelForwardVars {
        #[serde(deserialize_with = "kira_wire::null_default")]
        items: Vec<PanelForwardItemVar> = "Items", "items";
    }
    ResumeVars {
        app: String = "App", "app", required;
    }
    /// WorktreesVars fills the worktree folder offer; any vars with a Worktrees field fit.
    WorktreesVars {
        worktrees: String = "Worktrees", "worktrees";
    }
    /// MailMessage is one queued message of a mailbox delivery.
    MailMessage {
        from: String = "From", "from";
        kind: String = "Kind", "kind";
        text: String = "Text", "text";
    }
    /// MailboxVars fills ade.mailbox.delivery: the queued messages for one session, oldest first,
    /// and the ref its receipt names.
    MailboxVars {
        #[serde(deserialize_with = "kira_wire::null_default")]
        messages: Vec<MailMessage> = "Messages", "messages";
        r#ref: String = "Ref", "ref";
    }
    /// ChildFinishedVars fills ade.child.finished: the child task and where its files are.
    ChildFinishedVars {
        title: String = "Title", "title";
        id: String = "ID", "id";
        folder: String = "Folder", "folder";
        handover: String = "Handover", "handover";
    }
    /// RepoChangeVars fills ade.repo.change: what changed on which repository's branch.
    RepoChangeVars {
        kind: String = "Kind", "kind";
        repo: String = "Repo", "repo";
        branch: String = "Branch", "branch";
    }
    /// AgentReadVars fills ade.agent.read, the agent.read reply.
    AgentReadVars {
        name: String = "Name", "name";
        state: String = "State", "state";
        tool: String = "Tool", "tool";
        tool_age: String = "ToolAge", "toolAge";
        folder: String = "Folder", "folder";
        step: String = "Step", "step";
        handover: String = "Handover", "handover";
        waiting: i64 = "Waiting", "waiting";
        message: String = "Message", "message";
        age: String = "Age", "age";
        cut: i64 = "Cut", "cut";
    }
    NoVars {
    }
}
