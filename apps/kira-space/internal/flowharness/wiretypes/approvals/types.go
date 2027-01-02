// Package approvals is the test copy of the wire types of internal/approvals.
package approvals

import (
	"encoding/json"
)

type Item struct {
	ID        string          `json:"id"`
	Kind      string          `json:"kind"`
	CreatedAt int64           `json:"createdAt"`
	ExpiresAt int64           `json:"expiresAt"`
	Origin    Origin          `json:"origin"`
	Target    Target          `json:"target"`
	Operation Operation       `json:"operation"`
	Reason    string          `json:"reason"`
	AgentNote string          `json:"agentNote,omitempty"`
	Payload   json.RawMessage `json:"payload"`
}

type Origin struct {
	Client  string `json:"client"`
	Cwd     string `json:"cwd"`
	Task    string `json:"task"`
	TaskID  string `json:"taskId,omitempty"`
	Step    string `json:"step"`
	Source  string `json:"source"`
	Session string `json:"session,omitempty"`
}

type Target struct {
	Name     string `json:"name"`
	Kind     string `json:"kind"`
	Color    string `json:"color"`
	ReadOnly bool   `json:"readOnly"`
	Location string `json:"location"`
}

type Operation struct {
	Class string `json:"class"`
	Tone  string `json:"tone"`
}

type Result struct {
	ID    string `json:"id"`
	Code  string `json:"code"`
	Error string `json:"error"`
}

type AnswerArgs struct {
	IDs     []string                   `json:"ids"`
	Approve bool                       `json:"approve"`
	Options map[string]json.RawMessage `json:"options"`
}

const KindDbQuery = "db.query"
const KindDbResponse = "db.response"
const KindDbExemption = "db.exemption"
const KindTaskCreate = "task.create"
const KindWorktreePrepare = "worktree.prepare"
const KindScriptRun = "script.run"
const KindExecRun = "exec.run"
const KindExecResponse = "exec.response"
