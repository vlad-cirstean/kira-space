// Package agentusage is the test copy of the wire types of apps/kira-space/internal/agentusage.
package agentusage

type Window struct {
	UsedPercent float64 `json:"usedPercent"`
	ResetsAt    int64   `json:"resetsAt"`
}

type Snapshot struct {
	State     string  `json:"state"`
	FiveHour  *Window `json:"fiveHour"`
	SevenDay  *Window `json:"sevenDay"`
	UpdatedAt int64   `json:"updatedAt"`
}

const StateOK = "ok"
const StateWaiting = "waiting"
const StateOff = "off"
