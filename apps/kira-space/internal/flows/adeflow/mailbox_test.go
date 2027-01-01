package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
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
// is delivered once its prompt is reported; an unknown name is invalid and names the task's agents.
func TestAgentMailbox(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newTLFixtureWith(t, map[string][]fakeagent.Action{"*": {{WaitFile: hold}}})
	repo, _ := f.app.CloneWithMain(filepath.Join(f.app.Work, "api"))
	rec := f.app.ImportRepo(t, repo.Dir)
	task := createTask(t, f.app, "Mail work", rec.ID)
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
	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventPrompt})
	b := tools(t, f.app)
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

	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventTurnEnd})
	testx.WaitUntil(t, 5*time.Second, func() bool {
		confirmMail(t, f.app, l.TerminalID)
		evs := messageEvents(t, f)
		return len(evs) == 2 && evs[0].DeliveredAt != 0 && evs[1].DeliveredAt != 0
	})
	evs := messageEvents(t, f)
	if evs[0].Text != "first note" || evs[1].Text != "second note" || evs[0].DeliveredAt != evs[1].DeliveredAt {
		t.Fatalf("messages = %+v, want both delivered together, oldest first", evs)
	}

	// An idle session takes a message at once.
	turnEnd(t, f.app, l.TerminalID)
	if _, err := b.SendMessage(ctx, f.orch, name, "third note", ""); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 5*time.Second, func() bool {
		confirmMail(t, f.app, l.TerminalID)
		evs := messageEvents(t, f)
		return len(evs) == 3 && evs[2].DeliveredAt != 0
	})
}

// Mail for an orchestrator with no session queues; the next orchestrator's launch message holds
// only the oldest messages that fit under agentmcp.MaxLaunchQuotedBytes quoted, and the rest wait
// for its first turn end.
func TestOrchestratorMailFold(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	app := wireapp.New(t, wireapp.WithTrackerGrace(time.Second))
	claude(app, map[string][]fakeagent.Action{"*": {{WaitFile: hold}}})
	task := createTask(t, app, "Mail fold")
	f := &tlFixture{app: app, task: task}
	from := agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleStep}
	for _, marker := range []string{"MAILFOLD-ONE", "MAILFOLD-TWO"} {
		res, err := tools(t, app).SendMessage(ctx, from, "orchestrator", marker+" "+strings.Repeat("x", 30<<10), "")
		if err != nil {
			t.Fatal(err)
		}
		if len(res.Queued) != 1 || res.Queued[0] != "orchestrator" {
			t.Fatalf("SendMessage = %+v, want Queued for the orchestrator", res)
		}
	}

	l, err := app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	openLaunch(t, app, l)
	waitSession(t, app, l.SessionID, "running")
	var args string
	testx.WaitUntil(t, waitFor, func() bool {
		files, _ := filepath.Glob(filepath.Join(app.FakeDir, "*.args"))
		for _, p := range files {
			if raw, _ := os.ReadFile(p); strings.Contains(string(raw), "MAILFOLD-ONE") {
				args = string(raw)
				return true
			}
		}
		return false
	})
	if strings.Contains(args, "MAILFOLD-TWO") {
		t.Fatal("the launch message holds both messages, over agentmcp.MaxLaunchQuotedBytes")
	}
	testx.WaitUntil(t, waitFor, func() bool {
		confirmMail(t, app, l.TerminalID)
		evs := messageEvents(t, f)
		return len(evs) == 2 && evs[0].DeliveredAt != 0
	})
	if evs := messageEvents(t, f); evs[1].DeliveredAt != 0 {
		t.Fatalf("the second message is delivered at launch: %+v", evs[1])
	}

	agentEvent(t, app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventTurnEnd})
	testx.WaitUntil(t, 5*time.Second, func() bool {
		confirmMail(t, app, l.TerminalID)
		return messageEvents(t, f)[1].DeliveredAt != 0
	})
}
