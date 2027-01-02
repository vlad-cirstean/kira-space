// Package scriptruns is the test copy of the wire types of internal/scriptruns.
package scriptruns

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/runoutcome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
)

type TaskChoice struct {
	ID    string `json:"id"`
	Title string `json:"title"`
}

type BranchChoice struct {
	ID       string `json:"id"`
	Label    string `json:"label"`
	Disabled bool   `json:"disabled"`
	Why      string `json:"why"`
}

type Needs struct {
	Tasks    []TaskChoice   `json:"tasks"`
	Branches []BranchChoice `json:"branches"`
}

type RunADE struct {
	TaskID      string `json:"taskId"`
	TaskTitle   string `json:"taskTitle"`
	BranchID    string `json:"branchId"`
	BranchLabel string `json:"branchLabel"`
}

type ListArgs struct {
	Limit  int    `json:"limit"`
	TaskID string `json:"taskId"`
}

type IDArgs struct {
	ID string `json:"id"`
}

type ResolveDirArgs struct {
	ScriptID string `json:"scriptId"`
}

type ResumeCommandArgs struct {
	RunID string `json:"runId"`
}

type ReadLogArgs struct {
	ID       string `json:"id"`
	AfterSeq int    `json:"afterSeq"`
}

type NextFiresArgs struct {
	Cron     string `json:"cron"`
	Timezone string `json:"timezone"`
	Count    int    `json:"count"`
}

type ScheduleArgs struct {
	ScriptID string              `json:"scriptId"`
	Secrets  map[string][]string `json:"secrets"`
}

type ScheduleStartArgs struct {
	ScheduleArgs
	Hash string `json:"hash"`
}

type ConfirmArgs struct {
	RunID   string              `json:"runId"`
	Hash    string              `json:"hash"`
	Secrets map[string][]string `json:"secrets"`
}

type LogPush struct {
	RunID  string     `json:"runId"`
	Chunks []LogChunk `json:"chunks"`
}

type RunArgs struct {
	ScriptID  string              `json:"scriptId"`
	Params    map[string][]string `json:"params"`
	Prompt    *string             `json:"prompt"`
	TaskID    string              `json:"taskId"`
	BranchID  string              `json:"branchId"`
	ListTasks bool                `json:"listTasks"`
}

type EnvVar struct {
	Name    string `json:"name"`
	Value   string `json:"value"`
	Secret  bool   `json:"secret"`
	FromVar string `json:"fromVar"`
	Saved   bool   `json:"saved"`
}

type Preview struct {
	Kind         string         `json:"kind"`
	Missing      []string       `json:"missing"`
	Blocker      string         `json:"blocker"`
	SecretIssue  string         `json:"secretIssue"`
	Dir          scripts.Dir    `json:"dir"`
	Body         string         `json:"body"`
	Prompt       []scripts.Part `json:"prompt"`
	Suffix       string         `json:"suffix"`
	Env          []EnvVar       `json:"env"`
	EnvSkipped   []string       `json:"envSkipped"`
	EnvSecret    bool           `json:"envSecret"`
	Command      string         `json:"command"`
	Model        string         `json:"model"`
	MaxBudgetUSD float64        `json:"maxBudgetUsd"`
	Timeout      string         `json:"timeout"`
	Tools        []string       `json:"tools"`
	Allowed      []string       `json:"allowedTools"`
	MCP          []string       `json:"mcpServers"`
	Hash         string         `json:"hash"`
	Needs        Needs          `json:"needs"`
	ADE          *RunADE        `json:"ade"`
}

type StartArgs struct {
	RunArgs
	Hash string `json:"hash"`
}

type TerminalStart struct {
	Token string `json:"token"`
	Cwd   string `json:"cwd"`
}

type Started struct {
	RunID    string         `json:"runId"`
	Terminal *TerminalStart `json:"terminal"`
}

type LogChunk struct {
	Seq    int    `json:"seq"`
	Stream string `json:"stream"`
	Text   string `json:"text"`
}

type LogPage struct {
	Chunks    []LogChunk `json:"chunks"`
	Truncated bool       `json:"truncated"`
}

type RestoreItem struct {
	RunID       string     `json:"runId"`
	ScriptID    string     `json:"scriptId"`
	ScriptName  string     `json:"scriptName"`
	Color       string     `json:"color"`
	Kind        string     `json:"kind"`
	Trigger     Trigger    `json:"trigger"`
	TaskID      string     `json:"taskId"`
	TaskTitle   string     `json:"taskTitle"`
	BranchID    string     `json:"branchId"`
	BranchLabel string     `json:"branchLabel"`
	Cwd         string     `json:"cwd"`
	Command     string     `json:"command"`
	Model       string     `json:"model"`
	Resume      bool       `json:"resume"`
	Params      []RunParam `json:"params"`
	EndedAt     int64      `json:"endedAt"`
	Hash        string     `json:"hash"`
	Status      string     `json:"status"`
	Reason      string     `json:"reason"`
}

type RestoreState struct {
	Items []RestoreItem `json:"items"`
}

type RestoreChoice struct {
	RunID string `json:"runId"`
	Hash  string `json:"hash"`
}

type RestoreArgs struct {
	Items []RestoreChoice `json:"items"`
}

type RestoreOutcome struct {
	RunID   string   `json:"runId"`
	Started *Started `json:"started"`
	Code    string   `json:"code"`
	Error   string   `json:"error"`
}

type RestoreResult struct {
	Items []RestoreOutcome `json:"items"`
}

type ResumeLaunch struct {
	Command string `json:"command"`
	Token   string `json:"token"`
}

type Trigger string

type RunParam struct {
	Name  string `json:"name"`
	Value string `json:"value"`
}

type RunTools struct {
	Tools        []string `json:"tools"`
	AllowedTools []string `json:"allowedTools"`
	McpServers   []string `json:"mcpServers"`
}

type Run struct {
	ID          string              `json:"id"`
	ScriptID    string              `json:"scriptId"`
	ScriptName  string              `json:"scriptName"`
	Color       string              `json:"color"`
	Kind        string              `json:"kind"`
	Trigger     Trigger             `json:"trigger"`
	State       string              `json:"state"`
	TerminalID  string              `json:"terminalId"`
	Cwd         string              `json:"cwd"`
	Command     string              `json:"command"`
	Outcome     *runoutcome.Outcome `json:"outcome"`
	CreatedAt   int64               `json:"createdAt"`
	StartedAt   *int64              `json:"startedAt"`
	FinishedAt  *int64              `json:"finishedAt"`
	Model       string              `json:"model"`
	SessionID   string              `json:"sessionId"`
	Provider    string              `json:"provider"`
	Prompt      string              `json:"prompt"`
	Params      []RunParam          `json:"params"`
	Tools       RunTools            `json:"tools"`
	ResumedFrom string              `json:"resumedFrom"`
	Resumable   bool                `json:"resumable"`
	TaskID      string              `json:"taskId"`
	TaskTitle   string              `json:"taskTitle"`
	BranchID    string              `json:"branchId"`
	BranchLabel string              `json:"branchLabel"`
}

const EnvFromPrefix = "env:"
const RestoreReady = "ready"
const RestoreRunning = "running"
const RestoreNeedsInput = "needsInput"
const RestoreGone = "gone"
const RestoreBlocked = "blocked"
const TriggerTerminal Trigger = "terminal"
const TriggerManual Trigger = "manual"
const TriggerADE Trigger = "ade"
const TriggerScheduled Trigger = "scheduled"
const TriggerMCP Trigger = "mcp"
const KindScript = "script"
const KindSmart = "smart"
const StateRunning = "running"
const StateWaiting = "waiting"
