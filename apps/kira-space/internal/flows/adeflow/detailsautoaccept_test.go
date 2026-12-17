package adeflow_test

import (
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Default rules: another agent's note edit and a wrong-stage draft are accepted at once, each with
// an auto.accept event, and the user undoes them. Contract ade-auto-accept-undo:
// tests/ui/ade-v2-timeline.spec.ts reads these.

const autoScenario = "ade-auto-accept-undo"

func autoEvents(t *testing.T, app *flowharness.App, taskID string) []adewire.TimelineEvent {
	t.Helper()
	tl, err := app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	var out []adewire.TimelineEvent
	for _, e := range tl.Events {
		if e.Kind == adewire.EventAutoAccept {
			out = append(out, e)
		}
	}
	return out
}

func undo(app *flowharness.App, taskID, eventID string) error {
	return app.W.AdeTask.UndoAccept(ctx, adewire.UndoAcceptArgs{TaskID: taskID, EventID: eventID})
}

func TestDetailsAutoAcceptUndo(t *testing.T) {
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Login form", rec.ID)
	folder := dfFolder(t, app, task.ID)

	const rel, body, edit = "notes/20261101T100000-s2.md", "Agent note.", "Agent note, edited."
	dfWrite(t, folder, rel, body)
	dfSyncAs(t, app, task.ID, "session-2", rel)
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "Newer note."}); err != nil {
		t.Fatal(err)
	}
	dfWrite(t, folder, rel, edit)
	reply := dfSyncAs(t, app, task.ID, "session-3", rel)
	if !strings.HasPrefix(reply, "accepted 1, pending user 0, invalid 0") {
		t.Fatalf("other agent's note edit reply = %q, want accepted", reply)
	}
	if !dfNoItem(t, app, task.ID) {
		t.Fatal("a details.edit approval is open with the default rules")
	}
	evs := autoEvents(t, app, task.ID)
	if len(evs) != 1 || evs[0].Cause != "note" || evs[0].Path != rel || !evs[0].Undoable || evs[0].Undone {
		t.Fatalf("auto.accept events = %+v, want one undoable note event", evs)
	}
	app.Contract(t, autoScenario, "Event#note", evs[0], dfMask, flowharness.Mask("at"))

	if err := undo(app, task.ID, evs[0].ID); err != nil {
		t.Fatalf("undo: %v", err)
	}
	if got := dfRead(t, folder, rel); got != body {
		t.Fatalf("note after undo = %q, want the earlier copy", got)
	}
	if !slices.Contains(dfHandoverBodies(t, app, task.ID), "note: "+body) {
		t.Fatalf("chain after undo = %q, want the earlier text", dfHandoverBodies(t, app, task.ID))
	}
	if got := autoEvents(t, app, task.ID); !got[0].Undone {
		t.Fatalf("event after undo = %+v, want undone", got[0])
	}
	if err := undo(app, task.ID, evs[0].ID); err == nil {
		t.Fatal("second undo succeeded")
	}

	// A later accepted edit blocks undoing the earlier one.
	dfWrite(t, folder, rel, edit)
	dfSyncAs(t, app, task.ID, "session-4", rel)
	first := autoEvents(t, app, task.ID)
	latest := first[len(first)-1]
	dfWrite(t, folder, rel, "Edited again.")
	dfSyncAs(t, app, task.ID, "session-5", rel)
	if err := undo(app, task.ID, latest.ID); err == nil || !strings.Contains(err.Error(), "E_CONFLICT") {
		t.Fatalf("undo after a later edit = %v, want a conflict", err)
	}
}

func TestDetailsStaleDraft(t *testing.T) {
	for _, reject := range []bool{false, true} {
		app := flowharness.New(t)
		setAgentRules(t, app, model.AgentPatch{RejectStaleDrafts: ptr(reject)})
		repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
		rec := importRepo(t, app, repo.Dir)
		task := createTask(t, app, "Login form", rec.ID)
		folder := dfFolder(t, app, task.ID)
		const rel = "handovers/draft-review.md"
		dfWrite(t, folder, rel, "Draft for another stage.\n")
		reply := dfSyncAs(t, app, task.ID, "session-2", rel)
		if reject {
			if !strings.Contains(reply, "rejected") && !strings.Contains(reply, "invalid 1") {
				t.Fatalf("reply with rejectStaleDrafts on = %q, want a rejection", reply)
			}
			continue
		}
		if !strings.HasPrefix(reply, "accepted 1, pending user 0, invalid 0") {
			t.Fatalf("reply = %q, want accepted as a stale draft", reply)
		}
	}
}
