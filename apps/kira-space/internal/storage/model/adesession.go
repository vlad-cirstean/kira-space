package model

import "fmt"

// AdeSessionStateRunning/AdeSessionStateStopped mirror ade_sessions.state's own CHECK constraint
// (migrations/0004_p129_ade_sessions.sql) — the two states ade.Tracker ever writes.
const (
	AdeSessionStateRunning = "running"
	AdeSessionStateStopped = "stopped"
)

// AdeSessionMode* mirror ade_sessions.mode's CHECK (migrations/0010_p146_ade_runs.sql).
const (
	AdeSessionModeTUI = "tui"
)

// AdeSession is one `ade_sessions` row: a task's interactive agent session, keyed on ID,
// not AgentSessionID (changes on /clear).
type AdeSession struct {
	ID             string `json:"id"`
	AgentSessionID string `json:"agentSessionId"`
	// Provider is the harness provider id that ran the conversation; resume uses it.
	Provider     string `json:"provider"`
	Cwd          string `json:"cwd"`
	State        string `json:"state"`
	TerminalID   string `json:"terminalId"`
	StartedAt    int64  `json:"startedAt"`
	LastActiveAt int64  `json:"lastActiveAt"`
	Mode         string `json:"mode"`
	TaskID       string `json:"taskId"`
	BranchID     string `json:"branchId"`
	Resumes      string `json:"resumes"`
	// Name is the name the orchestrator gave a spawned agent; "" for every other session.
	Name string `json:"name"`
	// Model and Effort are what a spawned agent was launched with; "" is the provider default.
	Model  string `json:"model"`
	Effort string `json:"effort"`
	// UnseenAt is the ms time the session finished unviewed; 0 = seen.
	UnseenAt int64 `json:"unseenAt"`
	// LastTool is the last tool name the session ran, LastToolAt its ms time; "" and 0 when none.
	LastTool   string `json:"lastTool"`
	LastToolAt int64  `json:"lastToolAt"`
	// LastMessage is the newest Stop or SubagentStop text at LastMessageAt ms; LastMessageSub
	// marks a subagent's.
	LastMessage    string `json:"lastMessage"`
	LastMessageAt  int64  `json:"lastMessageAt"`
	LastMessageSub bool   `json:"lastMessageSub"`
}

// Validate checks identity and shape fields no SQL constraint covers, failing earlier with a
// record-naming message.
func (s AdeSession) Validate() error {
	if s.ID == "" {
		return fmt.Errorf("model: ade session: id is required")
	}
	if s.TaskID == "" {
		return fmt.Errorf("model: ade session %q: taskId is required", s.ID)
	}
	if s.Mode != AdeSessionModeTUI {
		return fmt.Errorf("model: ade session %q: invalid mode %q", s.ID, s.Mode)
	}
	if s.Cwd == "" {
		return fmt.Errorf("model: ade session %q: cwd is required", s.ID)
	}
	if s.State != AdeSessionStateRunning && s.State != AdeSessionStateStopped {
		return fmt.Errorf("model: ade session %q: invalid state %q", s.ID, s.State)
	}
	return nil
}
