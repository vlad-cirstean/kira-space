// Package oplog is the test copy of the wire types of apps/kira-space/internal/oplog.
package oplog

type Step struct {
	Argv       string  `json:"argv"`
	ReadOnly   bool    `json:"readOnly"`
	ExitCode   *int    `json:"exitCode"`
	DurationMs *int    `json:"durationMs"`
	Status     string  `json:"status"`
	Stderr     *string `json:"stderr"`
}

type Record struct {
	ID               string  `json:"id"`
	StartedAt        string  `json:"startedAt"`
	DurationMs       *int    `json:"durationMs"`
	Category         string  `json:"category"`
	Kind             string  `json:"kind"`
	Status           string  `json:"status"`
	Module           string  `json:"module"`
	Trigger          string  `json:"trigger"`
	Source           string  `json:"source"`
	Subject          string  `json:"subject"`
	Command          *string `json:"command"`
	Error            *string `json:"error"`
	RepoRoot         string  `json:"repoRoot"`
	RepoName         string  `json:"repoName"`
	TaskID           string  `json:"taskId"`
	ParentID         string  `json:"parentId"`
	Background       bool    `json:"background"`
	Repeat           int     `json:"repeat"`
	Steps            []Step  `json:"steps"`
	StepsDropped     int     `json:"stepsDropped"`
	Cancellable      bool    `json:"cancellable"`
	ConnectionID     *string `json:"connectionId"`
	TabID            *string `json:"tabId"`
	Rows             *int    `json:"rows"`
	CommandTruncated bool    `json:"commandTruncated"`
	Path             *string `json:"path"`
	DelayMs          *int    `json:"delayMs,omitempty"`
}

const DbEventOpStart = "op:start"
const DbEventOpEnd = "op:end"
const DbHardCapRows = 20000
const FgCapacity = 500
const BgCapacity = 300
const MaxRows = 5000
const CategoryGit = "git"
const CategorySession = "session"
const CategoryMCP = "mcp"
const CategoryDB = "db"
const CategoryAgent = "agent"
const CategoryExec = "exec"
const ModuleGit = "git"
const ModuleADE = "ade"
const ModuleFiles = "files"
const ModuleVSCode = "vscode"
const ModuleApp = "app"
const ModuleDB = "database"
const ModuleExec = "exec"
const TriggerUser = "user"
const TriggerMCP = "mcp"
const TriggerAuto = "auto"
const StatusRunning = "running"
const StatusOK = "ok"
const StatusError = "error"
const StatusCancelled = "cancelled"
