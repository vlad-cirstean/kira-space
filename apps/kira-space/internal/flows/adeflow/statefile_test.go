package adeflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

func revOf(doc map[string]any) int {
	n, _ := doc["rev"].(int)
	return n
}

// P643 Part 5: state.yaml follows the board. A branch made with git through exec reaches the file
// with its setup status; a rewrite with no change keeps rev; an agent's edit is restored from Kira's bytes.
func TestDetailsStateFile(t *testing.T) {
	f := newRemoveFixture(t, []fakeagent.Action{{Name: "done"}})
	pending := stateYAML(t, f.app, f.task.ID, nil)
	task, _ := pending["task"].(map[string]any)
	if task["id"] != f.task.ID {
		t.Fatalf("state.yaml task = %v, want %s", task, f.task.ID)
	}

	f.agentCreate(t, "api", "feat/state")
	ready := stateYAML(t, f.app, f.task.ID, func(d map[string]any) bool {
		repos, _ := d["repos"].([]any)
		for _, r := range repos {
			row, _ := r.(map[string]any)
			setup, _ := row["setup"].(map[string]any)
			if row["branch"] == "feat/state" && setup["status"] == "done" {
				return true
			}
		}
		return false
	})
	if revOf(ready) <= revOf(pending) {
		t.Fatalf("rev %d after the changes, was %d: want it to grow", revOf(ready), revOf(pending))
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
