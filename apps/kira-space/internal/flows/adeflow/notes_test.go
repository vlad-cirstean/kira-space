package adeflow_test

import (
	"database/sql"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
)

// unified notes. Contract ade-notes: tests/ui/ade-v2-notes.spec.ts reads these.

const notesScenario = "ade-notes"

var notesMask = flowtest.Mask("id", "taskId", "runId", "branchId", "sessionId", "startedAt", "finishedAt", "exitCode",
	"createdAt", "updatedAt", "addedAt", "repliedAt", "sentAt", "attempt")

func states(hs []adewire.Handover) string {
	out := make([]string, len(hs))
	for i, h := range hs {
		out[i] = h.State + "/" + h.Source
	}
	return strings.Join(out, " ")
}

func TestUnifiedNotes(t *testing.T) {
	app := wireapp.New(t)
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)

	first := "Check the error states."
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{
		Title: "Login form", CodeRepoIDs: []string{rec.ID}, Notes: first,
	})
	if err != nil {
		t.Fatal(err)
	}
	if task.Notes != first {
		t.Fatalf("created task notes = %q, want the first note", task.Notes)
	}
	if hs := handovers(t, app, task.ID); len(hs) != 1 || hs[0].State != "note" || hs[0].Source != "user" || hs[0].Body != first {
		t.Fatalf("chain after create = %+v, want one user note", hs)
	}

	second := "Use the **new** API."
	added, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: second})
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, notesScenario, "AdeTaskService.AddNote", added, notesMask)
	if added.State != "note" || added.Source != "user" || added.ToStepID != "" || added.Body != second {
		t.Fatalf("AddNote = %+v", added)
	}

	// The agent records a draft; notes never count as a draft.
	folder := dfFolder(t, app, task.ID)
	dfWrite(t, folder, "handovers/draft-step.md", "Form wired.\nValidation missing.")
	dfSync(t, app, task.ID)
	if ds := taskOf(t, board(t, app), task.ID).HandoverDrafts; len(ds) != 1 || ds[0].Source != "agent" {
		t.Fatalf("drafts = %+v, want the agent's one draft", ds)
	}

	third := "Ship on Friday."
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: third}); err != nil {
		t.Fatal(err)
	}
	hs := handovers(t, app, task.ID)
	app.Contract(t, notesScenario, "AdeTaskService.Handovers#chain", adewire.HandoversResult{Handovers: hs}, notesMask)
	if got, want := states(hs), "note/user draft/agent note/user note/user"; got != want {
		t.Fatalf("chain = %q, want %q", got, want)
	}
	wantNotes := strings.Join([]string{third, second, first}, "\n\n")
	tk := taskOf(t, board(t, app), task.ID)
	app.Contract(t, notesScenario, "AdeTaskBoard.Board#notes", board(t, app), notesMask)
	if tk.Notes != wantNotes {
		t.Fatalf("task notes = %q, want %q", tk.Notes, wantNotes)
	}

	idsOf := func(hs []adewire.Handover) string {
		out := make([]string, len(hs))
		for i, h := range hs {
			out[i] = h.ID
		}
		return strings.Join(out, ",")
	}
	orderBefore := idsOf(handovers(t, app, task.ID))
	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: added.ID, Body: "Use the new API v2."}); err != nil {
		t.Fatal(err)
	}
	hs = handovers(t, app, task.ID)
	var edited adewire.Handover
	for _, h := range hs {
		if h.ID == added.ID {
			edited = h
		}
	}
	if !edited.Edited || edited.Body != "Use the new API v2." || edited.CreatedAt != added.CreatedAt {
		t.Fatalf("edited note = %+v", edited)
	}
	if idsOf(hs) != orderBefore {
		t.Fatalf("order changed after edit: %q", states(hs))
	}

	// Limits: a note may reach 1 MiB, draft rows stay at 16 KiB.
	long := strings.Repeat("x", 17*1024)
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: long}); err != nil {
		t.Fatalf("17 KiB note refused: %v", err)
	}
	var draft adewire.Handover
	for _, h := range handovers(t, app, task.ID) {
		if h.State == "draft" {
			draft = h
		}
	}
	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: draft.ID, Body: long}); err == nil {
		t.Fatal("17 KiB edit of a draft accepted")
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: strings.Repeat("x", 1<<20+1)}); err == nil {
		t.Fatal("note over 1 MiB accepted")
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: " \n"}); err == nil {
		t.Fatal("blank note accepted")
	}
	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: added.ID, Body: ""}); err != nil {
		t.Fatal(err)
	}
	for _, h := range handovers(t, app, task.ID) {
		if h.ID == added.ID {
			t.Fatal("emptied note still listed")
		}
	}

	// An archived task takes no new note and keeps the derived notes.
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: task.ID}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "late"}); err == nil {
		t.Fatal("archived task accepted a note")
	}
	arch, err := app.W.AdeTask.ArchivedTask(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil || !strings.Contains(arch.Task.Notes, first) {
		t.Fatalf("archived notes = %q, err %v", arch.Task.Notes, err)
	}
}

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
	app := wireapp.New(t)
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)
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
		var err error
		app.ReadDB(func(db *sql.DB) {
			err = db.QueryRow(`SELECT body FROM ade_task_handovers WHERE id = ?`, added.ID).Scan(&got)
		})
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
	app.ReadDB(func(db *sql.DB) {
		err = db.QueryRow(`SELECT count(*) FROM ade_task_handovers WHERE task_id = ?`, task.ID).Scan(&rows)
	})
	if err != nil || rows != 2 {
		t.Fatalf("note rows = %d, %v, want 2 (the refused note left nothing)", rows, err)
	}
}
