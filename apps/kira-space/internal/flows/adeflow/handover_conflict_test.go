package adeflow_test

import (
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// A save made on a copy older than the stored row is refused; the next save on the new copy lands.
func TestUpdateHandoverRefusesStaleBaseline(t *testing.T) {
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", "  - id: work\n    name: Work\n    kind: manual\n    session: true\n"))
	task := createTask(t, app, "Login form", "flow", rec.ID)
	note, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "First."})
	if err != nil {
		t.Fatal(err)
	}
	seen := note.UpdatedAt

	time.Sleep(5 * time.Millisecond)
	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: note.ID, Body: "Other window.", UpdatedAt: seen}); err != nil {
		t.Fatal(err)
	}
	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: note.ID, Body: "Stale.", UpdatedAt: seen}); err == nil {
		t.Fatal("a save over a newer row was accepted")
	}
	var latest adewire.Handover
	for _, h := range handovers(t, app, task.ID) {
		if h.ID == note.ID {
			latest = h
		}
	}
	if latest.Body != "Other window." {
		t.Fatalf("body = %q, want the other window's text kept", latest.Body)
	}
	if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: note.ID, Body: "Overwrite.", UpdatedAt: latest.UpdatedAt}); err != nil {
		t.Fatal(err)
	}
}
