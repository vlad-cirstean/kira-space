package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func messageEvents(t *testing.T, f *tlFixture) []adewire.TimelineEvent {
	t.Helper()
	var out []adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventMessage {
			out = append(out, e)
		}
	}
	return out
}

// A message to an open TUI session waits for its turn end, goes in one paste, oldest first, and
// is marked delivered; an unknown name is invalid and names the task's agents.
func TestAgentMailbox(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newTLFixtureWith(t, map[string][]fakeagent.Action{"*": {{WaitFile: hold}}})
	repo, _ := cloneWithMain(f.app, filepath.Join(f.app.Work, "api"))
	rec := importRepo(t, f.app, repo.Dir)
	task := createTask(t, f.app, "Mail work", "manual", rec.ID)
	f.task, f.orch = task, agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleOrchestrator}
	row := branchOf(t, board(t, f.app), task.ID, rec.ID)
	br, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: "feat/api-mail"})
	if err != nil {
		t.Fatal(err)
	}
	l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
	name := l.SessionID

	// Busy: the turn is open, so the message queues.
	f.app.W.Tracker.HandleEvent(harness.AgentEvent{TerminalID: l.TerminalID, Event: harness.EventPrompt})
	b := f.app.W.AdeBoard
	for _, text := range []string{"first note", "second note"} {
		if _, err := b.SendMessage(ctx, f.orch, name, text, ""); err != nil {
			t.Fatalf("SendMessage: %v", err)
		}
	}
	if _, err := b.SendMessage(ctx, f.orch, "nobody", "hi", ""); err == nil || !strings.Contains(err.Error(), name) {
		t.Fatalf("SendMessage unknown = %v, want a ToolError naming %s", err, name)
	}
	for _, e := range messageEvents(t, f) {
		if e.DeliveredAt != 0 {
			t.Fatalf("message %q delivered while the turn is open", e.Text)
		}
	}

	f.app.W.Tracker.HandleEvent(harness.AgentEvent{TerminalID: l.TerminalID, Event: harness.EventTurnEnd})
	testx.WaitUntil(t, 5*time.Second, func() bool {
		evs := messageEvents(t, f)
		return len(evs) == 2 && evs[0].DeliveredAt != 0 && evs[1].DeliveredAt != 0
	})
	evs := messageEvents(t, f)
	if evs[0].Text != "first note" || evs[1].Text != "second note" || evs[0].DeliveredAt != evs[1].DeliveredAt {
		t.Fatalf("messages = %+v, want both delivered together, oldest first", evs)
	}

	// An idle session takes a message at once.
	if _, err := b.SendMessage(ctx, f.orch, name, "third note", ""); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 5*time.Second, func() bool {
		evs := messageEvents(t, f)
		return len(evs) == 3 && evs[2].DeliveredAt != 0
	})
}
