package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// Contract ade-details-watch: tests/ui/ade-v2-details-watch.spec.ts reads these and runs the same
// scenario through the UI.

const dwScenario = "ade-details-watch"

type fileErr struct {
	path, msg string
	line      int
}

// dwNotes writes another agent's note, then a newer user note; returns the older and newer rels.
func dwNotes(t *testing.T, app *flowharness.App, taskID, folder, agentBody string) (older, newer string) {
	t.Helper()
	older = "notes/20261101T100000-s2.md"
	dfWrite(t, folder, older, agentBody)
	if reply := dfSyncAs(t, app, taskID, "session-2", older); !strings.HasPrefix(reply, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("session-2 note reply = %q", reply)
	}
	const newBody = "Newer note."
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: taskID, Body: newBody}); err != nil {
		t.Fatal(err)
	}
	for _, rel := range dfNotes(t, folder) {
		if dfRead(t, folder, rel) == newBody {
			newer = rel
		}
	}
	if newer == "" {
		t.Fatalf("notes = %v, want the newer note", dfNotes(t, folder))
	}
	return older, newer
}

func dwHold(t *testing.T) string {
	t.Helper()
	gate := filepath.Join(t.TempDir(), "gate")
	t.Cleanup(func() { _ = os.WriteFile(gate, nil, 0o644) })
	return gate
}
