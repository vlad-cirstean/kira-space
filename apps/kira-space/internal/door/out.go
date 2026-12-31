package door

import (
	"encoding/json"
	"fmt"
	"log/slog"
)

// Messages of the block's calls and notices.

// Settings is what the block reads of the settings.
type Settings struct {
	Api                ApiSettings   `json:"api"`
	DbMcp              DbMcpSettings `json:"dbMcp"`
	CacheBudgetMb      int           `json:"cacheBudgetMb"`
	ExpensiveQueryRows int           `json:"expensiveQueryRows"`
	LogLevel           string        `json:"logLevel"`
}

type ApiSettings struct {
	HTTPVersion      string `json:"httpVersion"`
	RequestTimeoutMs int    `json:"requestTimeoutMs"`
	MaxResponseMb    int    `json:"maxResponseMb"`
	SSLVerify        bool   `json:"sslVerify"`
	FollowRedirects  bool   `json:"followRedirects"`
	MaxRedirects     int    `json:"maxRedirects"`
	DisableCookieJar bool   `json:"disableCookieJar"`
}

// DbMcpSettings carries the exec rules, defaults and review as their stored JSON.
type DbMcpSettings struct {
	ServerEnabled        bool            `json:"serverEnabled"`
	PreviewResponses     bool            `json:"previewResponses"`
	FocusOnApproval      bool            `json:"focusOnApproval"`
	ExecRules            json.RawMessage `json:"execRules"`
	ExecDefaults         json.RawMessage `json:"execDefaults"`
	ExecReview           json.RawMessage `json:"execReview"`
	ExecRulesInvalid     bool            `json:"execRulesInvalid"`
	KeptRetentionMinutes int             `json:"keptRetentionMinutes"`
	ExecTool             bool            `json:"execTool"`
	ExecUnknown          string          `json:"execUnknown"`
}

type ServerEnabled struct {
	Enabled bool `json:"enabled"`
}

// OpStart opens an operation log row. The block mints the id and registers its cancel first.
type OpStart struct {
	ID      string `json:"id"`
	Kind    string `json:"kind"`
	Target  string `json:"target"`
	Command string `json:"command"`
	Source  string `json:"source"`
	TaskID  string `json:"taskId"`
}

type OpFinish struct {
	ID     string `json:"id"`
	Status string `json:"status"`
	Error  string `json:"error"`
}

type ExposedScripts struct {
	Scripts []ExposedScript `json:"scripts"`
}

// ExposedScript is a script an agent may run.
type ExposedScript struct {
	ID          string        `json:"id"`
	Name        string        `json:"name"`
	Description string        `json:"description"`
	Run         string        `json:"run"`
	Mode        string        `json:"mode"`
	Params      []ScriptParam `json:"params"`
}

// ScriptParam describes one parameter; a secret never shows a value.
type ScriptParam struct {
	Name     string   `json:"name"`
	Type     string   `json:"type"`
	Options  []string `json:"options"`
	Default  []string `json:"default"`
	Required bool     `json:"required"`
	Secret   bool     `json:"secret"`
	Saved    bool     `json:"saved"`
}

type ScriptPlanArgs struct {
	ScriptID string              `json:"scriptId"`
	Params   map[string][]string `json:"params"`
}

// ScriptPlan is what a run would do; a secret value is always empty.
type ScriptPlan struct {
	Hash      string        `json:"hash"`
	Command   string        `json:"command"`
	Cwd       string        `json:"cwd"`
	Blocker   string        `json:"blocker"`
	Missing   []string      `json:"missing"`
	Params    []ScriptValue `json:"params"`
	Env       []ScriptValue `json:"env"`
	EnvSecret bool          `json:"envSecret"`
}

type ScriptValue struct {
	Name    string `json:"name"`
	Value   string `json:"value"`
	Secret  bool   `json:"secret"`
	Saved   bool   `json:"saved"`
	FromVar string `json:"fromVar"`
}

// ScriptStart starts a planned run, refused when the script changed since the plan's hash.
type ScriptStart struct {
	ScriptID string              `json:"scriptId"`
	Params   map[string][]string `json:"params"`
	Hash     string              `json:"hash"`
}

type ScriptStarted struct {
	RunID string `json:"runId"`
}

type ScriptRunRef struct {
	RunID string `json:"runId"`
}

type ScriptRunFound struct {
	Run   ScriptRun `json:"run"`
	Found bool      `json:"found"`
}

type ScriptRunResult struct {
	Run ScriptRun `json:"run"`
}

type ScriptRun struct {
	ID         string `json:"id"`
	ScriptID   string `json:"scriptId"`
	ScriptName string `json:"scriptName"`
	State      string `json:"state"`
	Trigger    string `json:"trigger"`
	Reason     string `json:"reason"`
	ExitCode   *int   `json:"exitCode"`
	StartedAt  *int64 `json:"startedAt"`
	FinishedAt *int64 `json:"finishedAt"`
	// Headless is false for a terminal tab run, whose output is not stored.
	Headless bool `json:"headless"`
}

// ScriptLogArgs picks stored lines: the newest Limit (FromEnd) or the oldest, filtered by Contains.
type ScriptLogArgs struct {
	RunID    string `json:"runId"`
	FromEnd  bool   `json:"fromEnd"`
	Limit    int    `json:"limit"`
	Contains string `json:"contains"`
}

type ScriptLog struct {
	Lines     []ScriptLogLine `json:"lines"`
	Matched   int             `json:"matched"`
	Truncated bool            `json:"truncated"`
}

type ScriptLogLine struct {
	Seq    int    `json:"seq"`
	Stream string `json:"stream"`
	Text   string `json:"text"`
}

type ScriptLiveRuns struct {
	Runs []ScriptLiveRun `json:"runs"`
}

type ScriptLiveRun struct {
	ID         string `json:"id"`
	ScriptName string `json:"scriptName"`
	State      string `json:"state"`
	Trigger    string `json:"trigger"`
	StartedAt  *int64 `json:"startedAt"`
}

// GitOrigin is who asked for a git call.
type GitOrigin struct {
	Client    string `json:"client"`
	Cwd       string `json:"cwd"`
	SessionID string `json:"sessionId"`
	TaskID    string `json:"taskId"`
	StepID    string `json:"stepId"`
	RunID     string `json:"runId"`
	CallID    string `json:"callId"`
}

// GitCommand is a git call as the block parsed it.
type GitCommand struct {
	Dir     string   `json:"dir"`
	Verb    string   `json:"verb"`
	Sub     string   `json:"sub"`
	Op      string   `json:"op"`
	Effect  string   `json:"effect"`
	Branch  string   `json:"branch"`
	From    string   `json:"from"`
	Path    string   `json:"path"`
	Remote  string   `json:"remote"`
	URL     string   `json:"url"`
	Target  string   `json:"target"`
	Lease   bool     `json:"lease"`
	PlusRef bool     `json:"plusRef"`
	Flags   []string `json:"flags"`
	Argv    []string `json:"argv"`
}

type GitPlanArgs struct {
	Origin  GitOrigin  `json:"origin"`
	Argv    []string   `json:"argv"`
	Command GitCommand `json:"command"`
}

// GitPlan is the repository the exec rules judge and its folder.
type GitPlan struct {
	Repo string `json:"repo"`
	Dir  string `json:"dir"`
}

type GitRunArgs struct {
	Origin  GitOrigin  `json:"origin"`
	Argv    []string   `json:"argv"`
	Command GitCommand `json:"command"`
	// OpID is the operation log row the run belongs to.
	OpID string `json:"opId"`
}

type GitOutcome struct {
	Stdout    string   `json:"stdout"`
	Stderr    string   `json:"stderr"`
	ExitCode  int      `json:"exitCode"`
	Notes     []string `json:"notes"`
	Truncated bool     `json:"truncated"`
}

type GitProtectedArgs struct {
	Origin GitOrigin `json:"origin"`
}

type GitProtectedFiles struct {
	Paths []string `json:"paths"`
}

type GitWriteTarget struct {
	Root string `json:"root"`
	Path string `json:"path"`
}

type GitWriteVerdict struct {
	Protected bool `json:"protected"`
}

// InstallStatus has an empty Path when the agent's CLI was found nowhere probed.
type InstallStatus struct {
	Path   string   `json:"path"`
	Probed []string `json:"probed"`
}

type InstallServer struct {
	Name       string `json:"name"`
	URL        string `json:"url"`
	HelperPath string `json:"helperPath"`
}

type InstallCommand struct {
	Command string `json:"command"`
}

type InstallResult struct {
	Outcome string   `json:"outcome"`
	Detail  string   `json:"detail"`
	Probed  []string `json:"probed"`
}

type AuthorizeArgs struct {
	Reason    string `json:"reason"`
	Confirmed bool   `json:"confirmed"`
}

type AuthOutcome string

const (
	AuthGranted     AuthOutcome = "granted"
	AuthCancelled   AuthOutcome = "cancelled"
	AuthUnavailable AuthOutcome = "unavailable"
)

type Authorization struct {
	Outcome AuthOutcome `json:"outcome"`
}

// DockerContexts maps a context name to its endpoint host.
type DockerContexts struct {
	Hosts map[string]string `json:"hosts"`
}

type TaskRef struct {
	TaskID string `json:"taskId"`
}

// TaskTitle is empty for a task that is gone.
type TaskTitle struct {
	Title string `json:"title"`
}

// UserEnv is the environment of children that run user code, as KEY=value entries.
type UserEnv struct {
	Vars []Secret `json:"vars"`
}

func (e UserEnv) LogValue() slog.Value {
	type plain UserEnv
	return slog.StringValue(fmt.Sprintf("%+v", plain(e)))
}

// Approval is one pending approval; a Put with an id already listed replaces it.
type Approval struct {
	ID        string            `json:"id"`
	Kind      string            `json:"kind"`
	CreatedAt int64             `json:"createdAt"`
	ExpiresAt int64             `json:"expiresAt"`
	Origin    ApprovalOrigin    `json:"origin"`
	Target    ApprovalTarget    `json:"target"`
	Operation ApprovalOperation `json:"operation"`
	Reason    string            `json:"reason"`
	AgentNote string            `json:"agentNote"`
	Payload   json.RawMessage   `json:"payload"`
	Title     string            `json:"title"`
}

type ApprovalOrigin struct {
	Client  string `json:"client"`
	Cwd     string `json:"cwd"`
	Task    string `json:"task"`
	TaskID  string `json:"taskId"`
	Step    string `json:"step"`
	Source  string `json:"source"`
	Session string `json:"session"`
}

type ApprovalTarget struct {
	Name     string `json:"name"`
	Kind     string `json:"kind"`
	Color    string `json:"color"`
	ReadOnly bool   `json:"readOnly"`
	Location string `json:"location"`
}

type ApprovalOperation struct {
	Class string `json:"class"`
	Tone  string `json:"tone"`
}

type ApprovalRef struct {
	ID string `json:"id"`
}

// PromptOpen has no id: the core builds it from kind and ref.
type PromptOpen struct {
	Kind      string `json:"kind"`
	Ref       string `json:"ref"`
	Title     string `json:"title"`
	CreatedAt int64  `json:"createdAt"`
}

type PromptRef struct {
	Kind string `json:"kind"`
	Ref  string `json:"ref"`
}

type DbOpStarted struct {
	OpID           string  `json:"opId"`
	ConnectionID   *string `json:"connectionId"`
	TabID          *string `json:"tabId"`
	Kind           string  `json:"kind"`
	StartedAt      string  `json:"startedAt"`
	Incognito      bool    `json:"incognito"`
	DelayMs        int     `json:"delayMs"`
	Source         string  `json:"source"`
	ConnectionName string  `json:"connectionName"`
}

type DbOpEnded struct {
	OpID       string  `json:"opId"`
	Status     string  `json:"status"`
	DurationMs int     `json:"durationMs"`
	Rows       *int    `json:"rows"`
	Command    *string `json:"command"`
	Error      *string `json:"error"`
	Path       *string `json:"path"`
}

type IDs struct {
	IDs []string `json:"ids"`
}

// Process is a child of the block, counted in the app's metrics while Alive.
type Process struct {
	Pid   int  `json:"pid"`
	Alive bool `json:"alive"`
}
