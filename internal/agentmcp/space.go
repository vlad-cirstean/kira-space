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

// ToolError is a failure the agent can act on; its text is returned to the agent verbatim. Any other
// error reaches the agent as a generic failure.
type ToolError string

func (e ToolError) Error() string { return string(e) }

// SetupInfo is a worktree's prepare-script state: none (no worktree yet), running, ready or failed.
type SetupInfo struct {
	State string `json:"state"`
	Note  string `json:"note"`
}

// TaskRepo is a repo on the task and its branch, when created.
type TaskRepo struct {
	Repo       string    `json:"repo"`
	CodeRepoID string    `json:"codeRepoId"`
	Branch     *string   `json:"branch"`
	Worktree   string    `json:"worktree"`
	Setup      SetupInfo `json:"setup"`
	// Mismatch is set when the branch is not checked out in the row's own worktree folder.
	Mismatch *WorktreeMismatch `json:"mismatch,omitempty"`
}

// WorktreeMismatch says what the row's own folder holds instead of the task branch. CheckedOut is
// "HEAD" for a detached commit.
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

// TaskInfo is the task as an agent sees it.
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

// OperationInfo is one running operation of the task that an agent may stop.
type OperationInfo struct {
	OpID      string `json:"opId"`
	Kind      string `json:"kind"`
	Subject   string `json:"subject,omitempty"`
	StartedAt string `json:"startedAt"`
	ElapsedMs int64  `json:"elapsedMs"`
}

// CancelOperationResult is the engine's answer to a cancel.
type CancelOperationResult struct {
	OpID      string
	Kind      string
	Cancelled bool
}

// SpaceCall identifies the caller of a Space tool: the task, and the run or stage it works for.
type SpaceCall struct {
	TaskID string
	// RunID is the headless run behind the call, "" for a session.
	RunID string
	// StepID is the stage a session was opened for, "" for a run.
	StepID string
	// SessionID is the Kira session record that made the call, "" when unknown.
	SessionID string
	// Orchestrator is true for the orchestrator on its own task.
	Orchestrator bool
}

// MaxHandoverBytes bounds a handover body, whoever writes it.
const MaxHandoverBytes = 16 << 10

// SubmitFinish is step.finish's flush of the task files: the reply to append, or the refusal of an ok finish.
type SubmitFinish struct {
	Reply  string
	Refuse string
	// Summary is the step's draft handover: the run records it as its summary.
	Summary string
}

// SpaceTools is what the state tool calls; *ade.TaskBoard implements it. Every method acts
// on one task only. AcquireLease blocks until the user
// answers or the call wait ends; ctx ends when the caller is gone.
type SpaceTools interface {
	LeaseTools
	DeclareRepos(ctx context.Context, taskID string, repos []string) (TaskInfo, error)
	// SubmitForFinish is a run's step.finish flush of the task files; an ok finish with no draft is refused
	// while its result's route continues, except for a smart step.
	SubmitForFinish(ctx context.Context, call SpaceCall, status string, ok bool) (SubmitFinish, error)
	// FinishSession is a session's step.finish: it flushes the task files, marks the stage's draft
	// finished and asks the user to move the task on. The reply is a note for the agent.
	FinishSession(ctx context.Context, call SpaceCall) (string, error)
	// ListArtifacts lists every artifact of the task; a failing source is a gap, not an error.
	ListArtifacts(ctx context.Context, taskID string) (TaskArtifacts, error)
	// CancelOperation stops one of them; an unknown or finished id is a ToolError.
	CancelOperation(ctx context.Context, taskID, opID string) (CancelOperationResult, error)
	// RemoveWorktree removes one of the task's own worktrees the way the UI's Remove branch does. It never
	// discards uncommitted work: a dirty or busy worktree is a failed result. The git branch stays.
	RemoveWorktree(ctx context.Context, call SpaceCall, args RemoveWorktreeArgs) (RemoveWorktreeResult, error)
}

// fail turns an engine error into a tool result: a ToolError verbatim, anything else generic.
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

// RemoveWorktreeArgs names the task branch whose worktree goes.
type RemoveWorktreeArgs struct {
	Repo   string `json:"repo"`
	Branch string `json:"branch"`
	// Worktree is the row's worktree path; it picks the row instead of repo and branch.
	Worktree string `json:"worktree,omitempty"`
}

// RemoveWorktreeResult is worktree.remove's answer.
type RemoveWorktreeResult struct {
	Repo     string `json:"repo"`
	Branch   string `json:"branch"`
	Outcome  string `json:"outcome"`
	Worktree string `json:"worktree"`
	Next     string `json:"next"`
}
