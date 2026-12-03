package adeflow

import (
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

// SnapshotJSON is wf's canonical JSON as hashed on a task, library reference cleared, so a step
// moving into the library changes nothing.
func SnapshotJSON(wf adewire.Workflow) ([]byte, error) {
	steps := make([]adewire.WorkflowStep, len(wf.Steps))
	for i, s := range wf.Steps {
		s.Use = ""
		steps[i] = s
	}
	wf.Steps = steps
	return json.Marshal(wf)
}
