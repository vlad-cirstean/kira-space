package door

import (
	"encoding/json"
	"log/slog"
)

// Messages of the core's calls.

// LifeStart hands the block its home, the storage key and the user's prompt texts. Key is the 32
// raw bytes in base64, empty when the store is not available.
type LifeStart struct {
	Home  string      `json:"home"`
	Key   Secret      `json:"key"`
	Texts Texts       `json:"texts"`
	Store StoreStatus `json:"store"`
}

func (s LifeStart) LogValue() slog.Value { return printed(s) }

// StoreStatus is the state of the core's secret store, which the block shows but cannot derive.
type StoreStatus struct {
	Available        bool    `json:"available"`
	Backend          string  `json:"backend"`
	InsecureFallback bool    `json:"insecureFallback"`
	Reason           *string `json:"reason"`
}

// KeyRead asks the program for the storage key, before Start. MayCreate says the core found no
// sealed value of its own. UserConfirmed says the user chose a new key over sealed values: it lifts
// the program's own look, and only a missing item is ever made.
type KeyRead struct {
	Home          string `json:"home"`
	MayCreate     bool   `json:"mayCreate"`
	UserConfirmed bool   `json:"userConfirmed"`
}

// StorageKey answers KeyRead. State is ok, missing, refused, locked, malformed or failed; Key is
// the 32 raw bytes in base64 and empty unless State is ok.
type StorageKey struct {
	State string `json:"state"`
	Key   Secret `json:"key"`
}

func (s StorageKey) LogValue() slog.Value { return printed(s) }

// Texts is the user's prompt text overrides by prompt id; revision 0 when there is no file.
type Texts struct {
	Revision  uint64            `json:"revision"`
	Overrides map[string]string `json:"overrides"`
}

// LiveRefs are the tabs and tasks that still exist.
type LiveRefs struct {
	TabIDs  []string `json:"tabIds"`
	TaskIDs []string `json:"taskIds"`
}

type LifeStarted struct {
	// Go is the toolchain version of the program, which the app shows.
	Go string `json:"go"`
}

type LiveConnections struct {
	ConnectionIDs []string `json:"connectionIds"`
}

// SessionGrant names the agent session a token is minted for.
type SessionGrant struct {
	SessionID  string `json:"sessionId"`
	TaskID     string `json:"taskId"`
	StepID     string `json:"stepId"`
	RunID      string `json:"runId"`
	Cwd        string `json:"cwd"`
	Scope      string `json:"scope"`
	RunnerPort int    `json:"runnerPort"`
}

// Grant is the MCP entry of one agent; its headers hold the token.
type Grant struct {
	GrantID   string    `json:"grantId"`
	Name      string    `json:"name"`
	URL       string    `json:"url"`
	Headers   SecretMap `json:"headers"`
	TimeoutMs int64     `json:"timeoutMs"`
}

func (g Grant) LogValue() slog.Value { return printed(g) }

// GrantRef releases a grant; an unknown id is no error.
type GrantRef struct {
	GrantID string `json:"grantId"`
}

type SessionRef struct {
	SessionID string `json:"sessionId"`
}

// Restored has an empty GrantID when the session has no stored grant.
type Restored struct {
	GrantID string `json:"grantId"`
}

type SessionSet struct {
	SessionIDs []string `json:"sessionIds"`
}

// SessionPort is 0 while the session server is not running.
type SessionPort struct {
	Port int `json:"port"`
}

type AuditQuery struct {
	TaskID string `json:"taskId"`
	Limit  int    `json:"limit"`
}

type AuditTrail struct {
	Calls []AuditCall `json:"calls"`
	Total int         `json:"total"`
}

// AuditCall is one tool call with its approvals, oldest first; times are unix ms.
type AuditCall struct {
	ID                 string          `json:"id"`
	TaskID             string          `json:"taskId"`
	SessionID          string          `json:"sessionId"`
	StepID             string          `json:"stepId"`
	RunID              string          `json:"runId"`
	StartedMs          int64           `json:"startedMs"`
	EndedMs            *int64          `json:"endedMs"`
	Status             string          `json:"status"`
	Tool               string          `json:"tool"`
	ConnectionID       string          `json:"connectionId"`
	ConnectionName     string          `json:"connectionName"`
	Mode               string          `json:"mode"`
	Target             string          `json:"target"`
	Statement          string          `json:"statement"`
	StatementLen       int             `json:"statementLen"`
	StatementWithheld  bool            `json:"statementWithheld"`
	StatementTruncated bool            `json:"statementTruncated"`
	Summary            string          `json:"summary"`
	Error              string          `json:"error"`
	Approvals          []AuditApproval `json:"approvals"`
}

type AuditApproval struct {
	ID            string `json:"id"`
	CallID        string `json:"callId"`
	TaskID        string `json:"taskId"`
	SessionID     string `json:"sessionId"`
	StepID        string `json:"stepId"`
	RunID         string `json:"runId"`
	StartedMs     int64  `json:"startedMs"`
	EndedMs       *int64 `json:"endedMs"`
	Outcome       string `json:"outcome"`
	Subject       string `json:"subject"`
	Reason        string `json:"reason"`
	Stage         string `json:"stage"`
	ExemptionJSON string `json:"exemptionJson"`
}

// ApprovalAnswer resolves one of the block's approvals.
type ApprovalAnswer struct {
	Ref     string          `json:"ref"`
	Approve bool            `json:"approve"`
	Options json.RawMessage `json:"options"`
}

type OpRef struct {
	OpID string `json:"opId"`
}

type OpCancelled struct {
	Known bool `json:"known"`
}

// ExecSettings are the stored exec rules to check before a save and after a load.
type ExecSettings struct {
	ExecRules    json.RawMessage `json:"execRules"`
	ExecDefaults json.RawMessage `json:"execDefaults"`
	ExecUnknown  string          `json:"execUnknown"`
}

// ExecVerdict has an empty Error for valid settings.
type ExecVerdict struct {
	Error string `json:"error"`
}

type EnvBinding struct {
	Binding string `json:"binding"`
	Shell   bool   `json:"shell"`
}

// RunEnv is what a binding gives one run.
type RunEnv struct {
	Name      string     `json:"name"`
	Vars      RunEnvVars `json:"vars"`
	Skipped   []string   `json:"skipped"`
	HasSecret bool       `json:"hasSecret"`
}

func (e RunEnv) LogValue() slog.Value { return printed(e) }

type RunEnvVars []RunEnvVar

func (v RunEnvVars) LogValue() slog.Value { return printed(v) }

type RunEnvVar struct {
	Name   string `json:"name"`
	Value  Secret `json:"value"`
	Secret bool   `json:"secret"`
}

func (v RunEnvVar) LogValue() slog.Value { return printed(v) }
