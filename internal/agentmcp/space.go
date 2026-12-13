package agentmcp

import (
	"context"
	"errors"
	"log/slog"

	"github.com/modelcontextprotocol/go-sdk/mcp"
)

const (
	maxDeclareRepos = 20
)

// ToolError is a failure the agent can act on, returned verbatim; any other error reaches it
// generic.
type ToolError string

func (e ToolError) Error() string { return string(e) }

// SetupInfo is a worktree's prepare-script state: none (no worktree yet), running, ready or failed.
type SetupInfo struct {
	State string `json:"state"`
	Note  string `json:"note"`
}

type TaskRepo struct {
	Repo       string    `json:"repo"`
	CodeRepoID string    `json:"codeRepoId"`
	Branch     *string   `json:"branch"`
	Worktree   string    `json:"worktree"`
	Setup      SetupInfo `json:"setup"`
	// Mismatch is set when the branch is not checked out in the row's own worktree folder.
	Mismatch *WorktreeMismatch `json:"mismatch,omitempty"`
}

// WorktreeMismatch says what the row's folder holds instead of the task branch; CheckedOut is
// "HEAD" when detached.
type WorktreeMismatch struct {
	Folder     string `json:"folder" yaml:"folder"`
	CheckedOut string `json:"checkedOut" yaml:"checkedOut"`
}

// RegisteredRepo is a repo imported into Kira Space; only these can be declared.
type RegisteredRepo struct {
	Name       string `json:"name"`
	Nickname   string `json:"nickname"`
	CodeRepoID string `json:"codeRepoId"`
	Path       string `json:"path"`
}

type TaskInfo struct {
	Title      string           `json:"title"`
	JiraKey    string           `json:"jiraKey"`
	Workflow   string           `json:"workflow"`
	Step       string           `json:"step"`
	Repos      []TaskRepo       `json:"repos"`
	Registered []RegisteredRepo `json:"registered"`
}

// Outcomes of worktree.remove.
const (
	BranchDenied = "denied"
	BranchFailed = "failed"
)

type OperationInfo struct {
	OpID      string `json:"opId"`
	Kind      string `json:"kind"`
	Subject   string `json:"subject,omitempty"`
	StartedAt string `json:"startedAt"`
	ElapsedMs int64  `json:"elapsedMs"`
}

type CancelOperationResult struct {
	OpID      string
	Kind      string
	Cancelled bool
}

// SpaceCall identifies the caller of a Space tool: the task, and the run or stage it works for.
type SpaceCall struct {
	TaskID string
	RunID  string
	StepID string
	// SessionID is the Kira session record that made the call, "" when unknown.
	SessionID string
	// Role is the grant's Role.
	Role string
}

const MaxHandoverBytes = 16 << 10

// SubmitFinish is step.finish's task file flush: the reply to append, or the refusal of an ok
// finish.
type SubmitFinish struct {
	Reply  string
	Refuse string
	// Summary is the step's draft handover: the run records it as its summary.
	Summary string
}

// SpaceTools is what the state tool calls (*ade.TaskBoard implements it); every method acts on one
// task only.
type SpaceTools interface {
	DeclareRepos(ctx context.Context, taskID string, repos []string) (TaskInfo, error)
	// SubmitForFinish flushes task files on step.finish; an ok finish with no draft is refused
	// unless a smart step.
	SubmitForFinish(ctx context.Context, call SpaceCall, status string, ok bool) (SubmitFinish, error)
	// FinishSession flushes task files, marks the stage's draft finished and asks the user to move
	// on; the reply is a note.
	FinishSession(ctx context.Context, call SpaceCall) (string, error)
	// FinishStep records a step.finish on the task timeline; a session finish with no name and no
	// timeline use also runs the old engine's stage finish. The reply ends with the step list.
	FinishStep(ctx context.Context, call SpaceCall, args FinishStepArgs) (string, error)
	// SetSteps, EnterStep and GotoStep record the orchestrator's step list and moves; each reply is
	// the canonical step list.
	SetSteps(ctx context.Context, call SpaceCall, steps []StepEntry) (string, error)
	EnterStep(ctx context.Context, call SpaceCall, name string) (string, error)
	GotoStep(ctx context.Context, call SpaceCall, to, reason string) (string, error)
	// DecideStep records the orchestrator's answer to a finished step: accept, sendBack, skip or
	// divergence. The reply is the canonical step list.
	DecideStep(ctx context.Context, call SpaceCall, name, decision, reason string) (string, error)
	// PickWorkflow records the workflow name as given; there is no lookup.
	PickWorkflow(ctx context.Context, call SpaceCall, workflow, reason string) error
	// SetStatus appends a status event; a text over its limits is a ToolError.
	SetStatus(ctx context.Context, call SpaceCall, status, waitingOn, reason string) error
	// RecordNote writes a task note file as the caller.
	RecordNote(ctx context.Context, call SpaceCall, text string) error
	// SendMessage logs a message and queues it for delivery at the recipient's next turn end; an
	// unknown recipient is a ToolError naming the task's agents.
	SendMessage(ctx context.Context, call SpaceCall, to, text, branch string) (MessageResult, error)
	// LaunchAgent starts a named agent session on a task worktree; model and effort are checked
	// against what the provider offers, and a bad one is a ToolError naming the valid values.
	LaunchAgent(ctx context.Context, call SpaceCall, args LaunchAgentArgs) (LaunchAgentResult, error)
	// ListArtifacts lists the task's artifacts; a failing source is a gap, not an error.
	ListArtifacts(ctx context.Context, taskID string) (TaskArtifacts, error)
	// CancelOperation stops one of them; an unknown or finished id is a ToolError.
	CancelOperation(ctx context.Context, taskID, opID string) (CancelOperationResult, error)
	// RemoveWorktree removes a task worktree like the UI's Remove branch; a dirty or busy one
	// fails, the branch stays.
	RemoveWorktree(ctx context.Context, call SpaceCall, args RemoveWorktreeArgs) (RemoveWorktreeResult, error)
	// SetAgentBase records the base of a branch the agent rebased in Bash; the branch must contain
	// it.
	SetAgentBase(ctx context.Context, call SpaceCall, args SetBaseArgs) (SetBaseResult, error)
	// AddWorktree, SwitchBranch and RenameBranch run the git behind state worktree.add,
	// branch.switch and branch.rename; Kira tracks branches and worktrees only through them.
	AddWorktree(ctx context.Context, call SpaceCall, args AddWorktreeArgs) (GitStateResult, error)
	SwitchBranch(ctx context.Context, call SpaceCall, args SwitchBranchArgs) (GitStateResult, error)
	RenameBranch(ctx context.Context, call SpaceCall, args RenameBranchArgs) (GitStateResult, error)
}

// fail turns an engine error into a tool result: ToolError verbatim, else generic.
func fail(tool string, err error) *mcp.CallToolResult {
	var te ToolError
	if errors.As(err, &te) {
		return toolError(te.Error())
	}
	slog.Warn("agentmcp: space tool", "scope", "ade", "tool", tool, "err", err)
	return toolError("Kira Space could not complete that. Try again, or ask the user.")
}

// BranchRemoved is worktree.remove's success outcome; failed reuses the "failed" word.
const BranchRemoved = "removed"

type RemoveWorktreeArgs struct {
	Repo   string `json:"repo"`
	Branch string `json:"branch"`
	// Worktree is the row's worktree path; it picks the row instead of repo and branch.
	Worktree string `json:"worktree,omitempty"`
}

type SetBaseArgs struct {
	Repo   string `json:"repo,omitempty"`
	Branch string `json:"branch,omitempty"`
	Base   string `json:"base"`
}

// AddWorktreeArgs: Base creates Branch from it; without Base Branch must exist.
type AddWorktreeArgs struct {
	Repo   string `json:"repo,omitempty"`
	Branch string `json:"branch"`
	Base   string `json:"base,omitempty"`
}

// SwitchBranchArgs: Worktree defaults to the caller's own; Base creates Branch from it.
type SwitchBranchArgs struct {
	Worktree string `json:"worktree,omitempty"`
	Branch   string `json:"branch"`
	Base     string `json:"base,omitempty"`
}

type RenameBranchArgs struct {
	Repo   string `json:"repo,omitempty"`
	Branch string `json:"branch,omitempty"`
	Name   string `json:"name"`
}

// LaunchAgentArgs: exactly one of Repo and Worktree; empty Provider is the caller's provider, empty
// Model and Effort the provider's defaults, empty Sandbox none (else read or write).
type LaunchAgentArgs struct {
	Name, Prompt, Repo, Worktree, Provider, Model, Effort, Sandbox string
}

// LaunchAgentResult echoes what started; Note says what Kira could not check.
type LaunchAgentResult struct {
	Name, Provider, Model, Effort, Worktree, Sandbox, Note string
}

// GitStateResult is one bookkeeping action's outcome; Notes are what Kira Space did around git.
type GitStateResult struct {
	Repo     string   `json:"repo"`
	Branch   string   `json:"branch"`
	Worktree string   `json:"worktree,omitempty"`
	Notes    []string `json:"notes,omitempty"`
}

type SetBaseResult struct {
	Repo   string `json:"repo"`
	Branch string `json:"branch"`
	Base   string `json:"base"`
}

type RemoveWorktreeResult struct {
	Repo     string `json:"repo"`
	Branch   string `json:"branch"`
	Outcome  string `json:"outcome"`
	Worktree string `json:"worktree"`
	Next     string `json:"next"`
}
