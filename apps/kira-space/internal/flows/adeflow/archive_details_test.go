package adeflow_test

import (
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Archiving a task closes its open details.edit approval.
func TestArchiveClearsDetailsApproval(t *testing.T) {
	app := flowharness.New(t)
	setAgentRules(t, app, model.AgentPatch{ReviewDetailsEdits: ptr(true), RejectStaleDrafts: ptr(true)})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Login form", rec.ID)
	folder := dfFolder(t, app, task.ID)

	const rel = "notes/20261101T100000-s2.md"
	dfWrite(t, folder, rel, "Agent note.")
	dfSyncAs(t, app, task.ID, "session-2", rel)
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "Newer note."}); err != nil {
		t.Fatal(err)
	}
	dfWrite(t, folder, rel, "Agent note, edited.")
	dfSyncAs(t, app, task.ID, "session-3", rel)
	dfDetailsItem(t, app, task.ID)

	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: task.ID}); err != nil {
		t.Fatal(err)
	}
	if !dfNoItem(t, app, task.ID) {
		t.Fatal("details.edit approval stays open after the task is archived")
	}
}
