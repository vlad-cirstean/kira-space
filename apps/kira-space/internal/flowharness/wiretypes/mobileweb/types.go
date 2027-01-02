// Package mobileweb is the test copy of the wire types of apps/kira-space/internal/mobileweb.
package mobileweb

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
)

type DeviceBody struct {
	DeviceID string `json:"deviceId"`
	Label    string `json:"label"`
}

type PlanSettings struct {
	HistoryDays     int      `json:"historyDays"`
	OffDays         []string `json:"offDays"`
	WorkWeekendDays []string `json:"workWeekendDays"`
	WorkdayHours    float64  `json:"workdayHours"`
	SpanDayShare    float64  `json:"spanDayShare"`
}

type ErrorBody struct {
	Code    string `json:"code"`
	Message string `json:"message"`
	Reason  string `json:"reason,omitempty"`
}

type Computer struct {
	Docker *DockerSummary `json:"docker"`
}

type DockerSummary struct {
	State   string `json:"state"`
	Reason  string `json:"reason"`
	Running int    `json:"running"`
	Stopped int    `json:"stopped"`
	Total   int    `json:"total"`
}

type LaunchResult struct {
	SessionID string `json:"sessionId"`
}

type PermissionsBody struct {
	Write      bool `json:"write"`
	AgentInput bool `json:"agentInput"`
}

type MeBody struct {
	DeviceID         string          `json:"deviceId"`
	Label            string          `json:"label"`
	Permissions      PermissionsBody `json:"permissions"`
	AgentInputGlobal bool            `json:"agentInputGlobal"`
}

type TaskStatusResult struct {
	TaskID string `json:"taskId"`
	Status string `json:"status"`
}

type TaskDoneRequest struct {
	TaskID string `json:"taskId"`
	Done   *bool  `json:"done"`
}

type TaskDoneResult struct {
	TaskID string `json:"taskId"`
	Done   bool   `json:"done"`
}

type ReviewReplyResult struct {
	Comment gitsession.CommentEntry `json:"comment"`
}
