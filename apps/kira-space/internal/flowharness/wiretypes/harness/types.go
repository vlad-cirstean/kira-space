// Package harness is the test copy of the wire types of internal/harness.
package harness

type EventKind string

type AgentEvent struct {
	TerminalID           string    `json:"terminalId"`
	Event                EventKind `json:"event"`
	SessionID            string    `json:"sessionId"`
	Cwd                  string    `json:"cwd"`
	ToolName             string    `json:"toolName"`
	ToolUseID            string    `json:"toolUseId"`
	NotificationType     string    `json:"notificationType"`
	Message              string    `json:"message"`
	Source               string    `json:"source"`
	Reason               string    `json:"reason"`
	LastAssistantMessage string    `json:"lastAssistantMessage"`
	AgentID              string    `json:"agentId"`
	Background           int       `json:"background"`
}

type UserServer struct {
	Name      string `json:"name"`
	Transport string `json:"transport"`
	Target    string `json:"target"`
	Status    string `json:"status"`
}

const DefaultProvider = "claude"
const DefaultSandboxBin = "/usr/bin/sandbox-exec"
const StreamStdout = "stdout"
const StreamStderr = "stderr"
const StreamEvent = "event"
const IsolationGlob = "*-iso"
const EventSessionStart EventKind = "SessionStart"
const EventSessionEnd EventKind = "SessionEnd"
const EventPrompt EventKind = "UserPromptSubmit"
const EventToolStart EventKind = "PreToolUse"
const EventToolEnd EventKind = "PostToolUse"
const EventNotification EventKind = "Notification"
const EventTurnEnd EventKind = "Stop"
const EventSubagentEnd EventKind = "SubagentStop"
const EventReadRequest EventKind = "PermissionRequest"
const EventUsage EventKind = "KiraUsage"
const MaxHookMessageBytes = 200
const MaxReplyBytes = 32768
const OutcomeInstalled = "installed"
const OutcomeNotFound = "notFound"
const OutcomeInstallFailed = "installFailed"
const PromptMax = 524288
