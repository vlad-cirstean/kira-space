// Package runoutcome is the test copy of the wire types of internal/runoutcome.
package runoutcome

type Status string

type Source string

type Outcome struct {
	Status            Status   `json:"status"`
	Reason            string   `json:"reason"`
	Source            Source   `json:"source"`
	Reported          bool     `json:"reported"`
	ExitCode          *int     `json:"exitCode,omitempty"`
	LastError         string   `json:"lastError,omitempty"`
	OutputTail        string   `json:"outputTail,omitempty"`
	Summary           string   `json:"summary,omitempty"`
	Result            string   `json:"result,omitempty"`
	CostUSD           *float64 `json:"costUsd,omitempty"`
	PermissionDenials []string `json:"permissionDenials,omitempty"`
}

const StatusDone Status = "done"
const StatusFailed Status = "failed"
const StatusBlocked Status = "blocked"
const StatusCancelled Status = "cancelled"
const StatusSkipped Status = "skipped"
const SourceAgent Source = "agent"
const SourceExit Source = "exit"
const SourceTimeout Source = "timeout"
const SourceStart Source = "start"
const SourceUser Source = "user"
const SourceRestart Source = "restart"
const SourceVerify Source = "verify"
const SourceBudget Source = "budget"
const SourceSchedule Source = "schedule"
