package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// panel edit forward; contract ade-panel-forward: tests/ui/ade-v2-panel-forward.spec.ts reads
// these.

const pfScenario = "ade-panel-forward"

var pfMask = flowtest.Mask("at", "key", "sessionId", "taskId")

func pfOffer(t *testing.T, app *wireapp.App, taskID string) adewire.PanelForward {
	t.Helper()
	got, err := app.W.AdeTask.PanelForward(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("PanelForward: %v", err)
	}
	return got
}

func TestPanelForward(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newTaskFixture(t, []fakeagent.Action{{WaitFile: hold}})
	app, taskID := f.app, f.taskID
	task := adewire.TaskArgs{TaskID: taskID}

	// 1. No agent session ever existed: edits record nothing, so there is nothing to forward.
	body := "alpha\nbravo\ncharlie\ndelta\necho\nfoxtrot\ngolf\nSENTINEL-FAR\n"
	note, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: taskID, Body: body})
	if err != nil {
		t.Fatal(err)
	}
	if got := pfOffer(t, app, taskID); len(got.Items) != 0 || len(got.Targets) != 0 {
		t.Fatalf("offer before any agent session = %+v, want none", got)
	}
	if _, err := app.W.AdeTask.ForwardPanelEdits(ctx, task); err == nil {
		t.Fatal("ForwardPanelEdits with nothing pending answered, want a refusal")
	}

	// 2. An interactive session runs in the step: each item's net change is offered.
	launch := f.start(t, "feat/api-pf")
	waitSession(t, app, launch.SessionID, "running")

	for _, b := range []string{"alpha\nbravo EDIT\ncharlie\ndelta\necho\nfoxtrot\ngolf\nSENTINEL-FAR\n", "alpha\nbravo final\ncharlie\ndelta\necho\nfoxtrot\ngolf\nSENTINEL-FAR\n"} {
		if err := app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: note.ID, Body: b}); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: taskID, Text: "Runbook https://wiki.example/runbook"}); err != nil {
		t.Fatal(err)
	}
	title := "Fix login form"
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: taskID, Patch: adewire.TaskPatch{Title: &title}}); err != nil {
		t.Fatal(err)
	}

	offer := pfOffer(t, app, taskID)
	kinds := make([]string, len(offer.Items))
	for i, it := range offer.Items {
		kinds[i] = it.Kind
	}
	if strings.Join(kinds, ",") != "note,link,field" || len(offer.Targets) != 1 || offer.Targets[0].SessionID != launch.SessionID ||
		offer.Unreachable != 0 {
		t.Fatalf("offer = %+v, want note, link, field and one target", offer)
	}
	for _, want := range []string{"-bravo", "+bravo final", "+ Fix login form", "- Fix login", "https://wiki.example/runbook"} {
		if !strings.Contains(offer.Preview, want) {
			t.Fatalf("preview lacks %q:\n%s", want, offer.Preview)
		}
	}
	if strings.Contains(offer.Preview, "SENTINEL-FAR") || strings.Contains(offer.Preview, "EDIT") {
		t.Fatalf("preview carries unchanged or intermediate text:\n%s", offer.Preview)
	}
	hhmm := time.UnixMilli(note.CreatedAt).Format("15:04")
	pfClock := flowtest.Replace(hhmm, "12:00")
	app.Contract(t, pfScenario, "AdeTaskService.PanelForward#pending", offer, pfMask, pfClock)

	// 3. Forward: the agent gets exactly the preview, and the set clears.
	app.Contract(t, pfScenario, "args:AdeTaskService.ForwardPanelEdits", task)
	res, err := app.W.AdeTask.ForwardPanelEdits(ctx, task)
	if err != nil || len(res.Sent) != 1 || res.Sent[0] != launch.SessionID || len(res.Failed) != 0 {
		t.Fatalf("ForwardPanelEdits = %+v, %v, want the session in sent", res, err)
	}
	app.Contract(t, pfScenario, "AdeTaskService.ForwardPanelEdits", res, pfMask)
	if got := pfOffer(t, app, taskID); len(got.Items) != 0 {
		t.Fatalf("offer after the forward = %+v, want none", got)
	}

	// 4. The agent ends: the set drops and a forward refuses.
	if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: taskID, Text: "Docs https://wiki.example/docs"}); err != nil {
		t.Fatal(err)
	}
	if got := pfOffer(t, app, taskID); len(got.Items) != 1 {
		t.Fatalf("offer = %+v, want the docs link", got)
	}
	if err := app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: launch.SessionID}); err != nil {
		t.Fatal(err)
	}
	queued, err := app.W.AdeTask.ForwardPanelEdits(ctx, task)
	if err != nil || len(queued.Sent) != 0 {
		t.Fatalf("ForwardPanelEdits with no live agent = %+v, %v, want a queued message and none sent", queued, err)
	}
	if got := pfOffer(t, app, taskID); len(got.Items) != 0 {
		t.Fatalf("offer after the queued forward = %+v, want none", got)
	}

	// 5. Dismiss clears a pending set without forwarding it.
	again := f.start(t, "feat/api-pf-2")
	waitSession(t, app, again.SessionID, "running")
	if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: taskID, Text: "Spec https://wiki.example/spec"}); err != nil {
		t.Fatal(err)
	}
	if got := pfOffer(t, app, taskID); len(got.Items) != 1 {
		t.Fatalf("offer = %+v, want the spec link", got)
	}
	app.Contract(t, pfScenario, "args:AdeTaskService.DismissPanelEdits", task)
	if err := app.W.AdeTask.DismissPanelEdits(ctx, task); err != nil {
		t.Fatal(err)
	}
	if got := pfOffer(t, app, taskID); len(got.Items) != 0 {
		t.Fatalf("offer after Dismiss = %+v, want none", got)
	}
}
