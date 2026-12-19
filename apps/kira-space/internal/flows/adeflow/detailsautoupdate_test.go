package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Details auto-update: any task folder save pushes that board, so panels refetch with no Refresh.

const (
	duScenario  = "ade-details-autoupdate"
	duQuiet     = 300 * time.Millisecond // the watch debounce
	boardWindow = 30 * time.Millisecond  // the board push coalescing window
)

func duMask(taskID string) []flowharness.ContractOption {
	return []flowharness.ContractOption{dfMask, flowharness.Mask("closedAt"), flowharness.Replace(taskID, "T_alerts")}
}

// duNamesTask matches a board push that names the task and has no refs change.
func duNamesTask(t *testing.T, taskID string) func(flowtest.Event) bool {
	return func(ev flowtest.Event) bool {
		var p adewire.BoardChangedEvent
		ev.Decode(t, &p)
		return !p.Refs && slices.Contains(p.TaskIDs, taskID)
	}
}

// An accepted edit of the newest proof raises one proof event and a board push, bumping rev.
func TestDetailsAutoUpdateAgentProofEdit(t *testing.T) {
	gate := dwHold(t)
	f := newBRFixture(t, []fakeagent.Action{{WaitFile: gate, Name: "done"}}, false)
	app := f.app
	opts := duMask(f.task.ID)
	folder := dfFolder(t, app, f.task.ID)
	f.start(t, "feat/work")
	waitSession(t, app, f.sid, "running")
	writeProof(t, folder, "second", "Second", "markdown", "table")
	testx.WaitUntil(t, waitFor, func() bool {
		for _, p := range taskProofs(t, app, f.task.ID) {
			if p.Slug == "second" && len(p.Steps) == 2 {
				return true
			}
		}
		return false
	})

	// Let the new proof's own event land so the mark sees only the edit.
	app.Events.Wait(t, proof.ChannelChanged, nil, waitFor)
	time.Sleep(2 * duQuiet)
	mark := app.Events.Mark()
	writeProof(t, folder, "second", "Second", "table")
	testx.WaitUntil(t, waitFor, func() bool {
		for _, p := range taskProofs(t, app, f.task.ID) {
			if p.Slug == "second" && len(p.Steps) == 1 {
				return true
			}
		}
		return false
	})
	ev := app.Events.WaitAfter(t, mark, adewire.ChannelBoard, duNamesTask(t, f.task.ID), waitFor)
	app.Contract(t, duScenario, "event:kira:adetask:board#proofEdit", ev.Data, opts...)
	if got := app.Events.Since(mark, proof.ChannelChanged); len(got) != 1 {
		t.Fatalf("proof events = %+v, want one for an accepted edit", got)
	}
	app.Contract(t, duScenario, "AdeTaskService.TaskProofs#edited", adewire.TaskProofsResult{Proofs: taskProofs(t, app, f.task.ID)}, opts...)
	_ = os.WriteFile(gate, nil, 0o644)
	waitSession(t, app, f.sid, "stopped")
}

// a link, note or handover write pushes only its own task, no refs; Contract
// ade-details-autoupdate (#scopedPush).
func TestDetailsScopedPushes(t *testing.T) {
	app := flowharness.New(t)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Fix login", rec.ID)
	opts := duMask(task.ID)

	// push runs write; each raised board push must name only the task, refs false.
	push := func(name string, write func()) []flowtest.Event {
		t.Helper()
		time.Sleep(3 * boardWindow) // let earlier pushes land
		mark := app.Events.Mark()
		write()
		app.Events.WaitAfter(t, mark, adewire.ChannelBoard, duNamesTask(t, task.ID), waitFor)
		time.Sleep(3 * boardWindow)
		evs := app.Events.Since(mark, adewire.ChannelBoard)
		for _, ev := range evs {
			var p adewire.BoardChangedEvent
			ev.Decode(t, &p)
			if p.Refs || len(p.TaskIDs) != 1 || p.TaskIDs[0] != task.ID {
				t.Fatalf("%s pushed %s, want only task %s with refs false", name, ev.Data, task.ID)
			}
		}
		return evs
	}

	var note adewire.Handover
	evs := push("AddNote", func() {
		var err error
		if note, err = app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "A note with https://notes.example/a in it."}); err != nil {
			t.Fatal(err)
		}
	})
	app.Contract(t, duScenario, "event:kira:adetask:board#scopedPush", evs[0].Data, opts...)
	push("UpdateHandover", func() {
		if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: note.ID, Body: "Edited https://notes.example/a"}); err != nil {
			t.Fatal(err)
		}
	})
	var link adewire.LinkResult
	push("AddLink", func() {
		var err error
		if link, err = app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: "Runbook https://wiki.example/runbook"}); err != nil {
			t.Fatal(err)
		}
	})
	push("EditLink", func() {
		if _, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: link.Artifact.ID, Text: "https://wiki.example/runbook-v2"}); err != nil {
			t.Fatal(err)
		}
	})
	push("RemoveArtifact", func() {
		if err := app.W.AdeTask.RemoveArtifact(ctx, adewire.RemoveArtifactArgs{TaskID: task.ID, ID: link.Artifact.ID}); err != nil {
			t.Fatal(err)
		}
	})
	push("DismissFoundLink", func() {
		if err := app.W.AdeTask.DismissFoundLink(ctx, adewire.DismissFoundLinkArgs{TaskID: task.ID, URL: "https://notes.example/a"}); err != nil {
			t.Fatal(err)
		}
	})
}
