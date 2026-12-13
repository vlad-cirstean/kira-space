package adeflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// stateYAML waits until the task's state.yaml parses and ok accepts it, then returns it.
func stateYAML(t *testing.T, app *flowharness.App, taskID string, ok func(map[string]any) bool) map[string]any {
	t.Helper()
	folder := dfFolder(t, app, taskID)
	var doc map[string]any
	testx.WaitUntil(t, waitFor, func() bool {
		raw, err := os.ReadFile(filepath.Join(folder, "state.yaml"))
		if err != nil {
			return false
		}
		var d map[string]any
		if yaml.Unmarshal(raw, &d) != nil {
			return false
		}
		doc = d
		return ok == nil || ok(d)
	})
	return doc
}
