// Package agentmcp is the test copy of the wire types of internal/agentmcp.
package agentmcp

type CreateTaskRepo struct {
	Repo string `json:"repo"`
	Base string `json:"base,omitempty"`
}

type CreateTaskArgs struct {
	Title    string           `json:"title"`
	Workflow string           `json:"workflow,omitempty"`
	Repos    []CreateTaskRepo `json:"repos,omitempty"`
	Brief    string           `json:"brief"`
}

type CreateTaskResult struct {
	Outcome string `json:"outcome"`
	TaskID  string `json:"taskId,omitempty"`
	Title   string `json:"title"`
	Next    string `json:"next"`
}

type Item struct {
	ID      string `json:"id"`
	Status  string `json:"status"`
	Message string `json:"message"`
	Fix     string `json:"fix,omitempty"`
}

type SpaceCall struct {
	TaskID    string
	RunID     string
	StepID    string
	SessionID string
	Role      string
}

type LaunchAgentArgs struct {
	Name     string
	Prompt   string
	Repo     string
	Worktree string
	Provider string
	Model    string
	Effort   string
}

type PrepareResult struct {
	Items []Item
	Next  string
}

type LaunchAgentResult struct {
	Name     string
	Provider string
	Model    string
	Effort   string
	Worktree string
	Note     string
}

type StepEntry struct {
	Name   string       `json:"name"`
	Goal   string       `json:"goal,omitempty"`
	OnFail string       `json:"onFail,omitempty"`
	State  string       `json:"state,omitempty"`
	Reason string       `json:"reason,omitempty"`
	Steps  *[]StepEntry `json:"steps,omitempty"`
}

type MessageResult struct {
	Delivered []string
	Queued    []string
	Note      string
}

type FinishStepArgs struct {
	Name    string
	Outcome string
	Reason  string
}

const MaxArtifactsPerCall = 20
const MaxArtifactsPerTask = 200
const MaxArtifactTitle = 200
const MaxArtifactURL = 2048
const MaxArtifactRef = 512
const ArtifactChangeRequest = "changeRequest"
const ArtifactIssue = "issue"
const ArtifactDeployment = "deployment"
const ArtifactDoc = "doc"
const ArtifactLink = "link"
const RoleOrchestrator = "orchestrator"
const RoleStep = "step"
const TaskCreated = "created"
const TaskDenied = "denied"
const TaskTimeout = "timeout"
const TaskFailed = "failed"
const StatusDone = "done"
const StatusPending = "pending"
const StatusWaiting = "waiting"
const StatusDenied = "denied"
const StatusFailed = "failed"
const StatusInvalid = "invalid"
const SetupApproval = "approval"
const MaxHandoverBytes = 16384
const MaxMessageBytes = 32768
const MaxLaunchQuotedBytes = 49152
const DefaultReadBytes = 4096
const MaxNoteBytes = 1048576
const MaxStatusRunes = 20
const EntrySkipped = "skipped"
const ServerName = "kira-space"
