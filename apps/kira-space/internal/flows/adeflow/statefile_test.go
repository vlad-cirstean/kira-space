package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

func revOf(doc map[string]any) int {
	n, _ := doc["rev"].(int)
	return n
}

// state.yaml follows the board: a branch made via git exec reaches the file with its setup status;
// an agent's edit is restored.
func TestDetailsStateFile(t *testing.T) {
	f := newRemoveFixture(t, []fakeagent.Action{{MCP: []fakeagent.MCPCall{stateCall("steps.set", map[string]any{"steps": []any{map[string]any{"name": "Seed"}}})}}, {WaitFile: filepath.Join(t.TempDir(), "never")}})
	hasBranch := func(name string) func(map[string]any) bool {
		return func(d map[string]any) bool {
			repos, _ := d["repos"].([]any)
			for _, r := range repos {
				row, _ := r.(map[string]any)
				setup, _ := row["setup"].(map[string]any)
				if row["branch"] == name && setup["status"] == "done" {
					return true
				}
			}
			return false
		}
	}
	// The agent session starts the writer that follows the board.
	f.start(t, "feat/state")
	first := stateYAML(t, f.app, f.task.ID, hasBranch("feat/state"))
	task, _ := first["task"].(map[string]any)
	if task["id"] != f.task.ID {
		t.Fatalf("state.yaml task = %v, want %s", task, f.task.ID)
	}
	f.agentCreate(t, "web", "feat/state2")
	ready := stateYAML(t, f.app, f.task.ID, hasBranch("feat/state2"))
	if revOf(ready) <= revOf(first) {
		t.Fatalf("rev %d after the change, was %d: want it to grow", revOf(ready), revOf(first))
	}

	folder := dfFolder(t, f.app, f.task.ID)
	// Settled: two reads with no board change between them hold the same rev (byte-equal skip).
	again := stateYAML(t, f.app, f.task.ID, nil)
	if revOf(again) != revOf(stateYAML(t, f.app, f.task.ID, nil)) {
		t.Fatal("rev moved with no change")
	}

	// Agent edit: Kira owns the file, a submit restores it.
	before := dfRead(t, folder, "state.yaml")
	dfWrite(t, folder, "state.yaml", "rev: 999\nhacked: true\n")
	dfSync(t, f.app, f.task.ID, "state.yaml")
	if got := dfRead(t, folder, "state.yaml"); strings.Contains(got, "hacked") || got != before {
		t.Fatalf("state.yaml after an agent edit and submit:\n%s\nwant Kira's bytes back", got)
	}
}
