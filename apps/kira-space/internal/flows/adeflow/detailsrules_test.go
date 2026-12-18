package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// Every agent write to a task file lands; the writer stays recorded. Contract ade-details-rules:
// tests/ui/ade-v2-details-rules.spec.ts reads these and runs the same scenario through the UI.

const drScenario = "ade-details-rules"

const drLinks = "links:\n  - {kind: doc, title: Design notes, ref: docs/design.md}\n"

var drMask = flowharness.Mask("id", "taskId", "at", "createdAt", "updatedAt", "sessionId", "expiresAt", "linkedAt", "addedAt", "deliveredAt")

// drAcceptedBy is the last writer the index recorded for a task file.
func drAcceptedBy(t *testing.T, app *flowharness.App, taskID, rel string) string {
	t.Helper()
	var by string
	if err := app.DB().QueryRow(`SELECT accepted_by FROM task_files WHERE task_id = ? AND rel_path = ?`, taskID, rel).Scan(&by); err != nil {
		t.Fatalf("accepted_by of %s: %v", rel, err)
	}
	return by
}

func drNote(t *testing.T, app *flowharness.App, taskID, body string) (h adewire.Handover, ok bool) {
	t.Helper()
	for _, c := range handovers(t, app, taskID) {
		if c.State == "note" && c.Body == body {
			return c, true
		}
	}
	return adewire.Handover{}, false
}

func TestDetailsWritesLand(t *testing.T) {
	f := newBRFixture(t, nil, false)
	app := f.app
	id := f.task.ID
	folder := dfFolder(t, app, id)
	older, newer := dwNotes(t, app, id, folder, "Agent note.")

	t.Run("user note edit lands", func(t *testing.T) {
		dfWrite(t, folder, newer, "Newer note, tuned.")
		if reply := dfSync(t, app, id, newer); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
			t.Fatalf("reply = %q", reply)
		}
	})

	t.Run("another agent's older note edit lands", func(t *testing.T) {
		dfWrite(t, folder, older, "Agent note, edited.")
		if reply := dfSyncAs(t, app, id, "session-3", older); !strings.HasPrefix(reply, "accepted 1, invalid 0") || strings.Contains(reply, "pending") {
			t.Fatalf("reply = %q, want accepted", reply)
		}
		if !dfNoApproval(t, app) {
			t.Fatal("an approval is open for another agent's note")
		}
		h, ok := drNote(t, app, id, "Agent note, edited.")
		if !ok || h.Source != "agent" || h.SessionID != "session-2" {
			t.Fatalf("note row = %+v, want the text with its creator session-2", h)
		}
		if by := drAcceptedBy(t, app, id, older); by != "session-3" {
			t.Fatalf("accepted_by = %q, want session-3", by)
		}
		app.Contract(t, drScenario, "AdeTaskService.Handovers#otherAgentNote", adewire.HandoversResult{Handovers: handovers(t, app, id)}, drMask)
	})

	t.Run("own note edit lands", func(t *testing.T) {
		own := "notes/20261102T100000-s1.md"
		dfWrite(t, folder, own, "Mine.")
		dfSync(t, app, id, own)
		dfWrite(t, folder, own, "Mine, edited.")
		if reply := dfSync(t, app, id, own); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
			t.Fatalf("own edit reply = %q", reply)
		}
		if _, ok := drNote(t, app, id, "Mine, edited."); !ok {
			t.Fatal("own note edit missing from the chain")
		}
	})

	t.Run("another agent's link edit lands", func(t *testing.T) {
		dfWrite(t, folder, "links.yaml", drLinks)
		if reply := dfSyncAs(t, app, id, "session-2", "links.yaml"); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
			t.Fatalf("session-2 link reply = %q", reply)
		}
		dfWrite(t, folder, "links.yaml", "links:\n  - {kind: doc, title: Design notes v2, ref: docs/design.md}\n")
		if reply := dfSync(t, app, id, "links.yaml"); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
			t.Fatalf("link edit reply = %q", reply)
		}
		arts := artifactsOf(t, app, id)
		if a, ok := findArtifact(arts, "doc", "Design notes v2"); !ok || a.Source != "agent" {
			t.Fatalf("artifacts = %+v, want the edited link", arts.Artifacts)
		}
		app.Contract(t, drScenario, "AdeTaskService.Artifacts#otherAgentLink", arts, drMask)
	})

	t.Run("two agents edit one file, the last write lands", func(t *testing.T) {
		dfWrite(t, folder, older, "First writer.")
		dfSyncAs(t, app, id, "session-2", older)
		dfWrite(t, folder, older, "Second writer.")
		if reply := dfSyncAs(t, app, id, "session-3", older); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
			t.Fatalf("reply = %q", reply)
		}
		if _, ok := drNote(t, app, id, "Second writer."); !ok {
			t.Fatalf("chain = %q, want the last write", dfHandoverBodies(t, app, id))
		}
	})

	t.Run("a draft for another step lands with a note", func(t *testing.T) {
		dfWrite(t, folder, "handovers/draft-review.md", "Draft for review.")
		reply := dfSync(t, app, id, "handovers/draft-review.md")
		if !strings.HasPrefix(reply, "accepted 1, invalid 0") || !strings.Contains(reply, "written for review; the task is on") {
			t.Fatalf("reply = %q, want accepted with the stage note", reply)
		}
		if got := dfRead(t, folder, "handovers/draft-review.md"); got != "Draft for review." {
			t.Fatalf("draft file = %q, want it kept", got)
		}
	})

	t.Run("deleting another agent's note lands", func(t *testing.T) {
		if err := os.Remove(filepath.Join(folder, older)); err != nil {
			t.Fatal(err)
		}
		if reply := dfSync(t, app, id, older); !strings.HasPrefix(reply, "accepted 1, invalid 0") {
			t.Fatalf("delete reply = %q", reply)
		}
		if _, ok := drNote(t, app, id, "Second writer."); ok {
			t.Fatal("deleted note still in the chain")
		}
		if !dfNoApproval(t, app) {
			t.Fatal("an approval is open after a delete")
		}
	})

	t.Run("no auto.accept or undo events", func(t *testing.T) {
		tl, err := app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: id})
		if err != nil {
			t.Fatal(err)
		}
		for _, e := range tl.Events {
			if strings.HasPrefix(e.Kind, "auto.") {
				t.Fatalf("event %q recorded for a file write", e.Kind)
			}
		}
		app.Contract(t, drScenario, "AdeTaskService.Timeline#landed", tl, drMask)
	})

	t.Run("outside save with no live agent is a banner only", func(t *testing.T) {
		dfWrite(t, folder, newer, "Edited in an outside editor.")
		time.Sleep(3 * 300 * time.Millisecond)
		var found bool
		for _, c := range dfDisk(t, app, id) {
			if c.Path == newer && c.State == "edited" {
				found = true
			}
		}
		if !found {
			t.Fatalf("disk changes = %+v, want the outside save listed", dfDisk(t, app, id))
		}
		if !dfNoApproval(t, app) {
			t.Fatal("an approval is raised for an outside save")
		}
		app.Contract(t, drScenario, "AdeTaskService.DetailsDiskChanges#outside", dfDisk(t, app, id), drMask)
	})
}
