// Package mobileterm is the test copy of the wire types of apps/kira-space/internal/mobileterm.
package mobileterm

type Hold struct {
	TerminalID string `json:"terminalId"`
	SessionID  string `json:"sessionId"`
	DeviceID   string `json:"deviceId"`
	Label      string `json:"label"`
	Connected  bool   `json:"connected"`
	Since      int64  `json:"since"`
	ReturnsAt  int64  `json:"returnsAt"`
}

const CloseReleased = 4000
const CloseReclaimed = 4001
const CloseReplaced = 4002
const CloseExit = 4003
const CloseTimeout = 4004
const CloseRevoked = 4005
