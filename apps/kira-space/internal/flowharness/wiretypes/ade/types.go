// Package ade is the test copy of the wire types of apps/kira-space/internal/ade.
package ade

type AgentItem struct {
	ID              string `json:"id"`
	Kind            string `json:"kind"`
	SessionID       string `json:"sessionId"`
	TaskID          string `json:"taskId"`
	TaskTitle       string `json:"taskTitle"`
	BranchID        string `json:"branchId"`
	BranchLabel     string `json:"branchLabel"`
	Provider        string `json:"provider"`
	Mode            string `json:"mode"`
	Working         bool   `json:"working"`
	Continue        string `json:"continue"`
	ContinueDefault bool   `json:"continueDefault"`
	State           string `json:"state"`
	Reason          string `json:"reason"`
}

type AgentChoice struct {
	ID       string `json:"id"`
	Continue bool   `json:"continue"`
}

const DbAuditPage = 200
const FilesWindowKeyPrefix = "adefiles-"
const AgentKindSession = "session"
const AgentModeTUI = "tui"
const AgentContinueOptional = "optional"
const AgentContinueRequired = "required"
const AgentReady = "ready"
const AgentUnavailable = "unavailable"
const WorktreesDir = "kira-space-wts"
