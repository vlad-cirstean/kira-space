package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// unified notes. Contract ade-notes: tests/ui/ade-v2-notes.spec.ts reads these.

const notesScenario = "ade-notes"

var notesMask = flowharness.Mask("id", "taskId", "runId", "branchId", "sessionId", "startedAt", "finishedAt", "exitCode",
	"createdAt", "updatedAt", "addedAt", "repliedAt", "sentAt", "attempt")

// noteBody builds an n-byte body with CRLF, trailing spaces and multibyte runes, which a save must
// not normalise.
func noteBody(n int) string {
	unit := "line  \r\nüñí — 日本語 ✓\n\t- [x] done \n"
	var sb strings.Builder
	for sb.Len()+len(unit) <= n {
		sb.WriteString(unit)
	}
	for sb.Len() < n {
		sb.WriteByte('x')
	}
	return sb.String()
}

// J-RUN-026: a maximum-size note survives a restart byte for byte; one byte more is refused.
func TestNoteOneMiBByteEqualAfterRestart(t *testing.T) {
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Big note", rec.ID)

	big := noteBody(1 << 20)
	added, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: big})
	if err != nil {
		t.Fatalf("AddNote 1 MiB: %v", err)
	}
	if added.Body != big {
		t.Fatalf("AddNote echoed %d bytes, want the %d saved byte for byte", len(added.Body), len(big))
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: big + "x"}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("AddNote over 1 MiB: %v, want E_BAD_REQUEST", err)
	}
	// Wire fixture for the UI copy spec: a body with every awkward byte, kept small.
	small := noteBody(12 << 10)
	row, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: small})
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, notesScenario, "AdeTaskService.AddNote#large", row, notesMask)

	check := func(label string) {
		t.Helper()
		var got string
		err := app.DB().QueryRow(`SELECT body FROM ade_task_handovers WHERE id = ?`, added.ID).Scan(&got)
		if err != nil || got != big {
			t.Fatalf("%s: DB row = %d bytes, %v; want the saved %d byte for byte", label, len(got), err, len(big))
		}
		var served string
		for _, h := range handovers(t, app, task.ID) {
			if h.ID == added.ID {
				served = h.Body
			}
		}
		if served != big {
			t.Fatalf("%s: Handovers serves %d bytes, want %d byte for byte", label, len(served), len(big))
		}
	}
	check("before restart")
	app.Restart()
	check("after restart")
	var rows int
	if err := app.DB().QueryRow(`SELECT count(*) FROM ade_task_handovers WHERE task_id = ?`, task.ID).Scan(&rows); err != nil || rows != 2 {
		t.Fatalf("note rows = %d, %v, want 2 (the refused note left nothing)", rows, err)
	}
}
