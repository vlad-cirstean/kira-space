package agentmcp

import (
	"context"
	"errors"
	"log/slog"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/internal/loginshell"
)

// ToolError is a failure the agent can act on, returned verbatim; any other error reaches it
// generic.
type ToolError string

func (e ToolError) Error() string { return string(e) }

// SetupApproval is a SetupInfo state: the user has not yet approved the prepare script.
const SetupApproval = "approval"

// SetupInfo is a worktree's prepare-script state: none (no worktree yet), running, ready, failed
// or approval.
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

// MaxHandoverBytes caps a handover, a draft and a create_task brief.
const MaxHandoverBytes = 16 << 10

// MaxMessageBytes caps a message.send text, an agent.spawn prompt and the owner's launch or send.
const MaxMessageBytes = 32 << 10

// MaxLaunchQuotedBytes caps a launch message once shell-quoted: it goes into one command line under
// terminal.MaxCommandBytes (64 KiB), and the rest of the line (flags, sandbox note) keeps the
// remaining 16 KiB.
const MaxLaunchQuotedBytes = 48 << 10

// LaunchMessageFits reports whether a launch message stays under MaxLaunchQuotedBytes quoted.
func LaunchMessageFits(text string) bool {
	return len(loginshell.Quote(text)) <= MaxLaunchQuotedBytes
}

// DefaultReadBytes is how much of a last message agent.read returns unless told otherwise.
const DefaultReadBytes = 4 << 10

// MaxNoteBytes caps a note.add text, the size of a notes file (taskfiles.MaxNoteBytes).
const MaxNoteBytes = 1 << 20

// MaxStatusRunes is the limit of a task's status, for the agent and the owner.
const MaxStatusRunes = 20

// SpaceTools is what the state tool calls (*ade.TaskBoard implements it); every method acts on one
// task only.
type SpaceTools interface {
	// FinishStep records a step.finish on the task timeline. The reply ends with the step list.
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
	// SetStatus appends the task's status for the orchestrator, "" clears it; a text over
	// MaxStatusRunes is a ToolError.
	SetStatus(ctx context.Context, call SpaceCall, text, reason string) error
	// RecordNote writes a task note file as the caller.
	RecordNote(ctx context.Context, call SpaceCall, text string) error
	// SendMessage logs a message and delivers it to an idle recipient now, a busy one at its turn
	// end; Queued names a recipient with no open session. An unknown recipient is a ToolError
	// naming the task's agents.
	SendMessage(ctx context.Context, call SpaceCall, to, text, branch string) (MessageResult, error)
	// ReplyComment stores the agent's reply under a review comment of the task and resolves it when
	// asked and unchanged since the send; an unknown id is a ToolError.
	ReplyComment(ctx context.Context, call SpaceCall, id, text string, resolve bool) (CommentReplyResult, error)
	// LaunchAgent starts a named agent session on a task worktree; model and effort are checked
	// against what the provider offers, and a bad one is a ToolError naming the valid values.
	LaunchAgent(ctx context.Context, call SpaceCall, args LaunchAgentArgs) (LaunchAgentResult, error)
	// ReadAgent reports another agent's state, handover and last message, cut to limit bytes from
	// the start. An unknown name is a ToolError naming the ones it may read.
	ReadAgent(ctx context.Context, call SpaceCall, name string, limit int) (string, error)
	// PrepareWorktrees gives the task's repo rows (one when repo is set) a worktree and runs their
	// prepare script, asking the user first where a script of someone else's branch would run. One
	// item per row; a call that waits on the user ends within the answer wait.
	PrepareWorktrees(ctx context.Context, call SpaceCall, repo string) (PrepareResult, error)
	// ListArtifacts lists the task's artifacts; a failing source is a gap, not an error.
	ListArtifacts(ctx context.Context, taskID string) (TaskArtifacts, error)
	// CancelOperation stops one of them; an unknown or finished id is a ToolError.
	CancelOperation(ctx context.Context, taskID, opID string) (CancelOperationResult, error)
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

// LaunchAgentArgs: at most one of Repo and Worktree, neither is the caller's own worktree; empty
// Provider is the caller's provider, empty Model and Effort the provider's defaults.
type LaunchAgentArgs struct {
	Name, Prompt, Repo, Worktree, Provider, Model, Effort string
}

// CommentReplyResult is the comment's state after a reply.
type CommentReplyResult struct {
	Resolved, Open bool
}

// PrepareResult is the reply of PrepareWorktrees.
type PrepareResult struct {
	Items []Item
	Next  string
}

// LaunchAgentResult echoes what started; Note says what Kira could not check.
type LaunchAgentResult struct {
	Name, Provider, Model, Effort, Worktree, Note string
}
