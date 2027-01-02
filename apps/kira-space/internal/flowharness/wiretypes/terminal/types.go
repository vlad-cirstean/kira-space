// Package terminal is the test copy of the wire types of internal/terminal.
package terminal

type DefaultCwdResult struct {
	Path string `json:"path"`
}

type OpenResult struct {
	Shell string `json:"shell"`
}

type WriteArgs struct {
	TerminalID string `json:"terminalId"`
	Data       string `json:"data"`
}

type ResizeArgs struct {
	TerminalID string `json:"terminalId"`
	Cols       int    `json:"cols"`
	Rows       int    `json:"rows"`
}

type CloseArgs struct {
	TerminalID string `json:"terminalId"`
}

type HoldArgs struct {
	TerminalID string `json:"terminalId"`
}

type HoldResult struct {
	End  int64 `json:"end"`
	Live bool  `json:"live"`
}

type AdoptArgs struct {
	TerminalID string `json:"terminalId"`
	WindowKey  string `json:"windowKey"`
}

type AdoptResult struct {
	Data      string `json:"data"`
	End       int64  `json:"end"`
	Truncated bool   `json:"truncated"`
	Exited    bool   `json:"exited"`
	ExitCode  *int   `json:"exitCode,omitempty"`
	Error     string `json:"error,omitempty"`
}

type Event struct {
	TerminalID string `json:"terminalId"`
	Data       string `json:"data,omitempty"`
	End        int64  `json:"end"`
	Exited     bool   `json:"exited"`
	ExitCode   *int   `json:"exitCode,omitempty"`
	Error      string `json:"error,omitempty"`
}

type OpenArgs struct {
	TerminalID        string `json:"terminalId"`
	Cwd               string `json:"cwd"`
	Cols              int    `json:"cols"`
	Rows              int    `json:"rows"`
	WindowKey         string `json:"windowKey"`
	Command           string `json:"command"`
	LaunchKind        string `json:"launchKind"`
	ScriptID          string `json:"scriptId"`
	ScriptLaunchToken string `json:"scriptLaunchToken"`
	AgentLaunchToken  string `json:"agentLaunchToken"`
}

const LaunchKindShell = "shell"
const LaunchKindAgent = "agent"
const LaunchKindScript = "script"
const MaxDim = 1000
const MaxCommandBytes = 65536
const MaxLaunchTokenBytes = 64
