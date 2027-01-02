package testseam

import (
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentsandbox"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeprovider"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// Service is the name the test calls are bound under.
const Service = "Test"

// Methods of service Test. Each takes ctx and at most its row's Args; a call that waits ends with
// ctx.
const (
	ClockAdvance       = Service + ".ClockAdvance"
	ClockWait          = Service + ".ClockWait"
	AgentGrant         = Service + ".AgentGrant"
	DbMcpGrant         = Service + ".DbMcpGrant"
	Release            = Service + ".Release"
	SyncTaskFiles      = Service + ".SyncTaskFiles"
	StopCheck          = Service + ".StopCheck"
	StopAnswer         = Service + ".StopAnswer"
	AgentEvent         = Service + ".AgentEvent"
	AgentAnswer        = Service + ".AgentAnswer"
	AgentHooks         = Service + ".AgentHooks"
	FlushAgentHooks    = Service + ".FlushAgentHooks"
	TrackerState       = Service + ".TrackerState"
	TrackerCompose     = Service + ".TrackerCompose"
	TrackerAbort       = Service + ".TrackerAbort"
	BoardState         = Service + ".BoardState"
	WaitBoard          = Service + ".WaitBoard"
	Terminal           = Service + ".Terminal"
	RunnerHeld         = Service + ".RunnerHeld"
	RunnerStopping     = Service + ".RunnerStopping"
	Operations         = Service + ".Operations"
	CancelOperation    = Service + ".CancelOperation"
	StartOperation     = Service + ".StartOperation"
	ExecuteWithoutOpID = Service + ".ExecuteWithoutOpID"
	SetExec            = Service + ".SetExec"
	SetHeldCaps        = Service + ".SetHeldCaps"
	KeepVariable       = Service + ".KeepVariable"
	WaitMaskReview     = Service + ".WaitMaskReview"
	HoldRepoWrite      = Service + ".HoldRepoWrite"
	FollowChecks       = Service + ".FollowChecks"
	CloseGitWindow     = Service + ".CloseGitWindow"
	Sandbox            = Service + ".Sandbox"
	InjectDenial       = Service + ".InjectDenial"
	FakeAgent          = Service + ".FakeAgent"
	HostLink           = Service + ".HostLink"
	HostStart          = Service + ".HostStart"
	HostState          = Service + ".HostState"
	HostStop           = Service + ".HostStop"
	Counts             = Service + ".Counts"
	SyncApiFiles       = Service + ".SyncApiFiles"
	SeedCollection     = Service + ".SeedCollection"
	SeedEnvironment    = Service + ".SeedEnvironment"

	HoldConfigSyncWrite = Service + ".HoldConfigSyncWrite"
	WaitConfigSyncWrite = Service + ".WaitConfigSyncWrite"
)

// The clocks ClockAdvance and ClockWait name.
const (
	ClockScheduler = "scheduler"
	ClockTasks     = "tasks"
	ClockPhone     = "phone"
	ClockAz        = "az"
)

type ClockAdvanceArgs struct {
	Clock string `json:"clock"`
	Ms    int64  `json:"ms"`
}

type ClockWaitArgs struct {
	Clock string `json:"clock"`
	// Waiters is how many timers must sleep on the clock.
	Waiters int `json:"waiters"`
}

// AgentGrantArgs is the agentmcp.Grant to register.
type AgentGrantArgs struct {
	RunID         string `json:"runId"`
	TaskID        string `json:"taskId"`
	SessionID     string `json:"sessionId"`
	Space         bool   `json:"space"`
	Role          string `json:"role"`
	Spawn         bool   `json:"spawn"`
	SpawnAgents   bool   `json:"spawnAgents"`
	ConfirmCreate bool   `json:"confirmCreate"`
	StepID        string `json:"stepId"`
	// Provider writes the MCP config; "" is the configured one.
	Provider   string `json:"provider"`
	RunnerPort int    `json:"runnerPort"`
}

// DbMcpGrantArgs is the dbmcp.SessionIdentity to grant.
type DbMcpGrantArgs struct {
	SessionID  string      `json:"sessionId"`
	TaskID     string      `json:"taskId"`
	StepID     string      `json:"stepId"`
	RunID      string      `json:"runId"`
	Cwd        string      `json:"cwd"`
	Scope      dbmcp.Scope `json:"scope"`
	RunnerPort int         `json:"runnerPort"`
}

// Grant is a live registration on an app MCP server, ended by Release.
type Grant struct {
	ID    string `json:"id"`
	URL   string `json:"url"`
	Token string `json:"token"`
}

// HoldArgs names a grant or hold.
type HoldArgs struct {
	ID string `json:"id"`
}

type SyncTaskFilesArgs struct {
	TaskID    string   `json:"taskId"`
	RunID     string   `json:"runId"`
	StepID    string   `json:"stepId"`
	SessionID string   `json:"sessionId"`
	Role      string   `json:"role"`
	Paths     []string `json:"paths"`
}

type SyncTaskFilesResult struct {
	Reply string `json:"reply"`
}

type SessionArgs struct {
	SessionID string `json:"sessionId"`
}

type TextResult struct {
	Text string `json:"text"`
}

// AgentEventArgs is harness.AgentEvent with the fields its own JSON leaves out.
type AgentEventArgs struct {
	TerminalID           string            `json:"terminalId"`
	Event                harness.EventKind `json:"event"`
	SessionID            string            `json:"sessionId"`
	Cwd                  string            `json:"cwd"`
	ToolName             string            `json:"toolName"`
	ToolUseID            string            `json:"toolUseId"`
	NotificationType     string            `json:"notificationType"`
	Message              string            `json:"message"`
	Source               string            `json:"source"`
	Reason               string            `json:"reason"`
	LastAssistantMessage string            `json:"lastAssistantMessage"`
	PromptSeen           bool              `json:"promptSeen"`
	MailRefs             []string          `json:"mailRefs"`
	AgentID              string            `json:"agentId"`
	Background           int               `json:"background"`
	Wakes                bool              `json:"wakes"`
	NeedsInput           bool              `json:"needsInput"`
	ReadPath             string            `json:"readPath"`
}

// AgentHooksArgs composes a launch; an empty TerminalID composes nothing and reads the status.
type AgentHooksArgs struct {
	Provider   string   `json:"provider"`
	TerminalID string   `json:"terminalId"`
	Cwd        string   `json:"cwd"`
	Command    string   `json:"command"`
	ConfigFile string   `json:"configFile"`
	AddDirs    []string `json:"addDirs"`
}

type AgentHooksResult struct {
	Command      string   `json:"command"`
	Env          []string `json:"env"`
	Running      bool     `json:"running"`
	SettingsPath string   `json:"settingsPath"`
}

// TrackerStateArgs names a terminal; SessionID, when set, is the record whose draft is read.
type TrackerStateArgs struct {
	TerminalID string `json:"terminalId"`
	SessionID  string `json:"sessionId"`
}

type TrackerStateResult struct {
	RecordID      string   `json:"recordId"`
	Found         bool     `json:"found"`
	PendingTaskID string   `json:"pendingTaskId"`
	DraftHeld     bool     `json:"draftHeld"`
	Reattached    []string `json:"reattached"`
}

type TrackerComposeArgs struct {
	TerminalID string `json:"terminalId"`
	Cwd        string `json:"cwd"`
	Command    string `json:"command"`
}

type TrackerComposeResult struct {
	Command string   `json:"command"`
	Env     []string `json:"env"`
}

type TerminalArgs struct {
	TerminalID string `json:"terminalId"`
}

type TerminalResult struct {
	WindowKey string `json:"windowKey"`
	Found     bool   `json:"found"`
	// Held is the output buffered during a move, nil when none is held.
	Held []byte `json:"held"`
}

type BoardStateArgs struct {
	BranchID string `json:"branchId"`
}

type BoardStateResult struct {
	Idle         bool `json:"idle"`
	FilesSession bool `json:"filesSession"`
}

type RunnerHeldArgs struct {
	// Item, when set, is asked about in Keeps.
	Item *livework.Item `json:"item"`
}

type RunnerHeldResult struct {
	Items []livework.Item `json:"items"`
	Keeps bool            `json:"keeps"`
}

type OperationsArgs struct {
	// ConnectionID, when set, is the connection ReadLaneOpen answers for.
	ConnectionID string `json:"connectionId"`
}

type Operation struct {
	OpID         string  `json:"opId"`
	Kind         string  `json:"kind"`
	Source       string  `json:"source"`
	StartedAt    string  `json:"startedAt"`
	ConnectionID *string `json:"connectionId"`
}

type OperationsResult struct {
	Running      []Operation `json:"running"`
	ReadLaneOpen bool        `json:"readLaneOpen"`
}

type CancelOperationArgs struct {
	OpID string `json:"opId"`
}

type CancelOperationResult struct {
	Found bool `json:"found"`
}

// StartOperationArgs is a running op on the app's operations log, cancellable: a cancel finishes it
// as cancelled.
type StartOperationArgs struct {
	TaskID   string `json:"taskId"`
	Category string `json:"category"`
	Kind     string `json:"kind"`
	Subject  string `json:"subject"`
	Trigger  string `json:"trigger"`
	Module   string `json:"module"`
}

type StartOperationResult struct {
	OpID string `json:"opId"`
}

// ExecuteWithoutOpIDArgs runs Statements on a live connection under no operation id, so the host
// mints one. The engine stream refuses such a request.
type ExecuteWithoutOpIDArgs struct {
	ConnectionID string   `json:"connectionId"`
	Statements   []string `json:"statements"`
}

// SetExecArgs changes the exec tool's limits; a nil field restores the app's own.
type SetExecArgs struct {
	TimeCapScale *float64 `json:"timeCapScale"`
	SearchPath   *string  `json:"searchPath"`
}

type SetHeldCapsArgs struct {
	PerResultBytes int `json:"perResultBytes"`
	TotalBytes     int `json:"totalBytes"`
}

// KeepVariableArgs is keptvars.Put.
type KeepVariableArgs struct {
	Scope  string          `json:"scope"`
	Name   string          `json:"name"`
	Value  json.RawMessage `json:"value"`
	Secret bool            `json:"secret"`
	Source keptvars.Source `json:"source"`
	Origin string          `json:"origin"`
	TTLMs  int64           `json:"ttlMs"`
}

type WaitMaskReviewArgs struct {
	ConnectionID string `json:"connectionId"`
}

type WaitMaskReviewResult struct {
	Pending int `json:"pending"`
}

type HoldRepoWriteArgs struct {
	Dir string `json:"dir"`
}

// FollowChecksArgs sets follow and focus of the repository at Dir; a nil field stays. Numbers are
// the change requests to ask about.
type FollowChecksArgs struct {
	Dir     string `json:"dir"`
	Follow  *bool  `json:"follow"`
	Focus   *bool  `json:"focus"`
	Numbers []int  `json:"numbers"`
}

type FollowChecksResult struct {
	// Awaited are the numbers whose new head has no checks yet.
	Awaited []int `json:"awaited"`
}

type CloseGitWindowArgs struct {
	Key string `json:"key"`
}

type SandboxResult struct {
	// Policies are in the order they were prepared.
	Policies   []agentsandbox.Policy `json:"policies"`
	WatchedRun string                `json:"watchedRun"`
}

type InjectDenialArgs struct {
	RunID  string `json:"runId"`
	Op     string `json:"op"`
	Target string `json:"target"`
}

type InjectDenialResult struct {
	Watched bool `json:"watched"`
}

type FakeAgentResult struct {
	Headless   []fakeprovider.HeadlessCall `json:"headless"`
	MCPConfigs int                         `json:"mcpConfigs"`
}

type HostLinkArgs struct {
	Cut bool `json:"cut"`
}

// HostStartArgs makes every start of the stand-in host fail with Fail; "" lets it start.
type HostStartArgs struct {
	Fail string `json:"fail"`
}

type HostStateResult struct {
	Running bool `json:"running"`
}

type HostStopArgs struct {
	HostID string `json:"hostId"`
}

type CountsResult struct {
	Goroutines int `json:"goroutines"`
	// HeldRepos are the git repositories a connection still holds.
	HeldRepos int `json:"heldRepos"`
}

// SeedVariable is a seeded variable; a Secret keeps its Value in the secret store, never in the
// file.
type SeedVariable struct {
	Name   string `json:"name"`
	Value  string `json:"value"`
	Secret bool   `json:"secret"`
}

type SeedCollectionArgs struct {
	Name string `json:"name"`
	// Binding is off, active or an environment file stem.
	Binding   string         `json:"binding"`
	Variables []SeedVariable `json:"variables"`
}

type SeedEnvironmentArgs struct {
	Name      string         `json:"name"`
	Variables []SeedVariable `json:"variables"`
}

type SeedResult struct {
	File string `json:"file"`
}

// HoldConfigSyncWriteArgs holds the Nth file a shared config apply writes from now on.
type HoldConfigSyncWriteArgs struct {
	N int `json:"n"`
}

type ConfigSyncWriteResult struct {
	Path string `json:"path"`
}

// Calls has one row per method of service Test.
var Calls = []hostcall.Method{
	{Name: ClockAdvance, Args: ClockAdvanceArgs{}, Result: hostcall.Empty{}},
	{Name: ClockWait, Args: ClockWaitArgs{}, Result: hostcall.Empty{}},
	{Name: AgentGrant, Args: AgentGrantArgs{}, Result: Grant{}},
	{Name: DbMcpGrant, Args: DbMcpGrantArgs{}, Result: Grant{}},
	{Name: Release, Args: HoldArgs{}, Result: hostcall.Empty{}},
	{Name: SyncTaskFiles, Args: SyncTaskFilesArgs{}, Result: SyncTaskFilesResult{}},
	{Name: StopCheck, Args: SessionArgs{}, Result: TextResult{}},
	{Name: StopAnswer, Args: SessionArgs{}, Result: TextResult{}},
	{Name: AgentEvent, Args: AgentEventArgs{}, Result: hostcall.Empty{}},
	{Name: AgentAnswer, Args: AgentEventArgs{}, Result: TextResult{}},
	{Name: AgentHooks, Args: AgentHooksArgs{}, Result: AgentHooksResult{}},
	{Name: FlushAgentHooks, Args: hostcall.Empty{}, Result: hostcall.Empty{}},
	{Name: TrackerState, Args: TrackerStateArgs{}, Result: TrackerStateResult{}},
	{Name: TrackerCompose, Args: TrackerComposeArgs{}, Result: TrackerComposeResult{}},
	{Name: TrackerAbort, Args: TerminalArgs{}, Result: hostcall.Empty{}},
	{Name: BoardState, Args: BoardStateArgs{}, Result: BoardStateResult{}},
	{Name: WaitBoard, Args: hostcall.Empty{}, Result: hostcall.Empty{}},
	{Name: Terminal, Args: TerminalArgs{}, Result: TerminalResult{}},
	{Name: RunnerHeld, Args: RunnerHeldArgs{}, Result: RunnerHeldResult{}},
	{Name: RunnerStopping, Args: hostcall.Empty{}, Result: hostcall.Empty{}},
	{Name: Operations, Args: OperationsArgs{}, Result: OperationsResult{}},
	{Name: CancelOperation, Args: CancelOperationArgs{}, Result: CancelOperationResult{}},
	{Name: StartOperation, Args: StartOperationArgs{}, Result: StartOperationResult{}},
	{Name: ExecuteWithoutOpID, Args: ExecuteWithoutOpIDArgs{}, Result: hostcall.Empty{}},
	{Name: SetExec, Args: SetExecArgs{}, Result: hostcall.Empty{}},
	{Name: SetHeldCaps, Args: SetHeldCapsArgs{}, Result: hostcall.Empty{}},
	{Name: KeepVariable, Args: KeepVariableArgs{}, Result: keptvars.Meta{}},
	{Name: WaitMaskReview, Args: WaitMaskReviewArgs{}, Result: WaitMaskReviewResult{}},
	{Name: HoldRepoWrite, Args: HoldRepoWriteArgs{}, Result: HoldArgs{}},
	{Name: FollowChecks, Args: FollowChecksArgs{}, Result: FollowChecksResult{}},
	{Name: CloseGitWindow, Args: CloseGitWindowArgs{}, Result: hostcall.Empty{}},
	{Name: Sandbox, Args: hostcall.Empty{}, Result: SandboxResult{}},
	{Name: InjectDenial, Args: InjectDenialArgs{}, Result: InjectDenialResult{}},
	{Name: FakeAgent, Args: hostcall.Empty{}, Result: FakeAgentResult{}},
	{Name: HostLink, Args: HostLinkArgs{}, Result: hostcall.Empty{}},
	{Name: HostStart, Args: HostStartArgs{}, Result: hostcall.Empty{}},
	{Name: HostState, Args: hostcall.Empty{}, Result: HostStateResult{}},
	{Name: HostStop, Args: HostStopArgs{}, Result: hostcall.Empty{}},
	{Name: Counts, Args: hostcall.Empty{}, Result: CountsResult{}},
	{Name: SyncApiFiles, Args: hostcall.Empty{}, Result: hostcall.Empty{}},
	{Name: SeedCollection, Args: SeedCollectionArgs{}, Result: SeedResult{}},
	{Name: SeedEnvironment, Args: SeedEnvironmentArgs{}, Result: SeedResult{}},
	{Name: HoldConfigSyncWrite, Args: HoldConfigSyncWriteArgs{}, Result: HoldArgs{}},
	{Name: WaitConfigSyncWrite, Args: HoldArgs{}, Result: ConfigSyncWriteResult{}},
}
