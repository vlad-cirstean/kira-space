// Package shell is the test copy of the wire types of internal/shell.
package shell

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appstorage"
)

type HotkeyState struct {
	State       string `json:"state"`
	Accelerator string `json:"accelerator"`
	Reason      string `json:"reason,omitempty"`
}

type QuitStatus struct {
	Asking   bool `json:"asking"`
	Agents   int  `json:"agents"`
	Runs     int  `json:"runs"`
	Scripts  int  `json:"scripts"`
	Other    int  `json:"other"`
	Keepable int  `json:"keepable"`
	Unsaved  int  `json:"unsaved"`
}

type WindowBounds = appstorage.WindowBounds

type WindowRecord = appstorage.WindowRecord

const HotkeyOff = "off"
const HotkeyActive = "active"
const HotkeyRequested = "requested"
const HotkeyFailed = "failed"
