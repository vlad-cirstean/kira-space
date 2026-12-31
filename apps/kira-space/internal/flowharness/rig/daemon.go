package rig

import (
	"encoding/json"
	"os"
	"path/filepath"
	"syscall"
)

// KillDaemon ends the runner daemon of a state dir; its sessions hang up with it.
func KillDaemon(state string) {
	raw, err := os.ReadFile(filepath.Join(state, "state.json"))
	if err != nil {
		return
	}
	var doc struct {
		Pid int `json:"pid"`
	}
	if json.Unmarshal(raw, &doc) == nil && doc.Pid > 0 {
		_ = syscall.Kill(doc.Pid, syscall.SIGKILL)
	}
}
