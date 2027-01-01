package mcpcall

import "time"

const (
	// AnswerWait bounds how long a blocked agent call waits for the user's answer.
	AnswerWait = 10 * time.Minute
	// Timeout is the longest an MCP tool holds a call (two answer waits plus run and margin). The
	// agent CLI must allow as long.
	Timeout = 35 * time.Minute
)
