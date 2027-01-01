package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// newFamilyFixture is a parent task with a child per title, and no session open yet.
func newFamilyFixture(t *testing.T, titles ...string) (*orFixture, *tlFixture, []string) {
	t.Helper()
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newORFixture(t, []fakeagent.Action{{WaitFile: hold}}, nil)
	setAgentRules(t, f.app, model.AgentPatch{ConfirmTaskCreate: ptr(false)})
	ids := make([]string, len(titles))
	for i, title := range titles {
		out := f.spawn(t, createArgs(title, "manual", "the brief"))
		ids[i] = wantSpawn(t, out).TaskID
	}
	return f, &tlFixture{app: f.app, task: f.orch, orch: agentmcp.SpaceCall{TaskID: f.orch.ID, Role: agentmcp.RoleOrchestrator}}, ids
}

// startParent opens an orchestrator session on the parent, its turn still unknown.
func startParent(t *testing.T, f *orFixture) adewire.Launch {
	t.Helper()
	l, err := f.app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: f.orch.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
	return l
}

func setDone(t *testing.T, f *orFixture, taskID string, done bool) {
	t.Helper()
	if _, err := f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: taskID, Patch: adewire.TaskPatch{Done: &done}}); err != nil {
		t.Fatalf("set done: %v", err)
	}
}

func finished(title, id string) string {
	return "Child task finished: " + title + " (child:" + id + ")."
}

func finishNotes(t *testing.T, f *tlFixture) []adewire.TimelineEvent {
	t.Helper()
	var out []adewire.TimelineEvent
	for _, e := range messageEvents(t, f) {
		if strings.HasPrefix(e.Text, "Child task finished:") {
			out = append(out, e)
		}
	}
	return out
}

// A child marked done starts a turn in the idle parent with one message; marking it done again
// adds nothing, finishing after a reopen tells it again.
func TestChildFinishWakesIdleParent(t *testing.T) {
	f, parent, ids := newFamilyFixture(t, "Alpha")
	l := startParent(t, f)
	prompted(t, f.app, l.TerminalID)
	turnEnd(t, f.app, l.TerminalID)
	seen := map[string]bool{}
	setDone(t, f, ids[0], true)
	ref := waitRefs(t, f.app, seen)
	input := fakeInput(f.app)
	for _, want := range []string{"Message from Kira:\n" + finished("Alpha", ids[0]), "Folder: "} {
		if !strings.Contains(input, want) {
			t.Fatalf("delivery lacks %q:\n%s", want, input)
		}
	}
	prompted(t, f.app, l.TerminalID, ref)
	if got := finishNotes(t, parent); len(got) != 1 || got[0].FromTitle != "Alpha" || got[0].MailState != adewire.MailDelivered {
		t.Fatalf("parent notes = %+v", got)
	}
	setDone(t, f, ids[0], true)
	if got := len(finishNotes(t, parent)); got != 1 {
		t.Fatalf("done twice left %d notes", got)
	}
	setDone(t, f, ids[0], false)
	setDone(t, f, ids[0], true)
	if got := len(finishNotes(t, parent)); got != 2 {
		t.Fatalf("finish after reopen left %d notes", got)
	}
}

// A busy parent gets both children's finishes in one paste at its turn end.
func TestChildFinishWaitsForBusyParent(t *testing.T) {
	f, parent, ids := newFamilyFixture(t, "Alpha", "Beta")
	l := startParent(t, f)
	prompted(t, f.app, l.TerminalID)
	setDone(t, f, ids[0], true)
	setDone(t, f, ids[1], true)
	time.Sleep(500 * time.Millisecond)
	if refs := mailRefs(f.app); len(refs) != 0 {
		t.Fatalf("pasted into a working turn: %v", refs)
	}
	turnEnd(t, f.app, l.TerminalID)
	ref := waitRefs(t, f.app, map[string]bool{})
	prompted(t, f.app, l.TerminalID, ref)
	got := finishNotes(t, parent)
	if len(got) != 2 || got[0].MailState != adewire.MailDelivered || got[1].MailState != adewire.MailDelivered || len(mailRefs(f.app)) != 1 {
		t.Fatalf("notes = %+v, refs = %v; want both in one paste", got, mailRefs(f.app))
	}
}

// Without a parent session the next launch carries the finish.
func TestChildFinishWaitsForParentLaunch(t *testing.T) {
	f, parent, ids := newFamilyFixture(t, "Alpha")
	setDone(t, f, ids[0], true)
	if got := finishNotes(t, parent); len(got) != 1 || got[0].MailState != adewire.MailQueued {
		t.Fatalf("notes = %+v, want one queued", got)
	}
	l := startParent(t, f)
	ref := waitRefs(t, f.app, map[string]bool{})
	if !strings.Contains(fakeInput(f.app), finished("Alpha", ids[0])) {
		t.Fatal("the launch message lacks the finish")
	}
	prompted(t, f.app, l.TerminalID, ref)
	waitMail(t, parent, finishNotes(t, parent)[0].Text, adewire.MailDelivered)
}

// Parent and child finishing at once neither deadlock nor lose the parent's note.
func TestChildAndParentFinishAtOnce(t *testing.T) {
	f, parent, ids := newFamilyFixture(t, "Alpha", "Beta", "Gamma")
	l := startParent(t, f)
	prompted(t, f.app, l.TerminalID)
	turnEnd(t, f.app, l.TerminalID)
	var wg sync.WaitGroup
	for _, id := range append(ids, f.orch.ID) {
		wg.Add(1)
		go func() {
			defer wg.Done()
			setDone(t, f, id, true)
		}()
	}
	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventTurnEnd})
	wg.Wait()
	if got := len(finishNotes(t, parent)); got != len(ids) {
		t.Fatalf("%d notes, want %d", got, len(ids))
	}
}

// Parent and child orchestrators message each other; other tasks and step agents are refused.
func TestMessagesBetweenParentAndChild(t *testing.T) {
	f, parent, ids := newFamilyFixture(t, "Alpha", "Beta")
	b := tools(t, f.app)
	child := agentmcp.SpaceCall{TaskID: ids[0], Role: agentmcp.RoleOrchestrator}
	childTL := &tlFixture{app: f.app, task: taskByID(t, f.app, ids[0])}

	res, err := b.SendMessage(ctx, parent.orch, "child:"+ids[0], "go on", "")
	if err != nil || len(res.Queued) != 1 {
		t.Fatalf("to child = %+v, %v", res, err)
	}
	if got := messageEvents(t, childTL); len(got) != 1 || got[0].From != "parent" || got[0].FromTitle != "Ship login" {
		t.Fatalf("child events = %+v", got)
	}
	if _, err := b.SendMessage(ctx, child, "parent", "done soon", ""); err != nil {
		t.Fatal(err)
	}
	if got := messageEvents(t, parent); len(got) != 1 || got[0].From != "child:"+ids[0] || got[0].FromTitle != "Alpha" {
		t.Fatalf("parent events = %+v", got)
	}

	step := agentmcp.SpaceCall{TaskID: ids[0], Role: agentmcp.RoleStep}
	for _, c := range []struct {
		call agentmcp.SpaceCall
		to   string
		want string
	}{
		{step, "parent", `{to: "orchestrator"}`},
		{child, "child:" + ids[1], "no child task"},
		{parent.orch, "child:nope", "child:" + ids[0]},
		{child, "sibling", "parent"},
	} {
		if _, err := b.SendMessage(ctx, c.call, c.to, "x", ""); err == nil || !strings.Contains(err.Error(), c.want) {
			t.Fatalf("to %q = %v, want a refusal holding %q", c.to, err, c.want)
		}
	}
}
