package claude

import (
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestAdeTimelineActions drives the state timeline actions from a task's TUI orchestrator: the
// list, an enter, a finish, a goto with a reason, a status and a note.
func TestAdeTimelineActions(t *testing.T) {
	f := newAdeFixture(t, nil)
	task := f.createTask(t, "Real timeline")
	launch, mark := f.openOrchestrator(t, task, "feat/real-timeline")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Call the state tool once per line, in order, then reply done. " +
		"1. action steps.set, args {steps: [{name: Plan}, {name: Build, onFail: Plan}, {name: Review}]}. " +
		"2. action step.enter, args {name: Plan}. " +
		"3. action step.finish, args {status: done}. " +
		"4. action step.goto, args {to: Review, reason: no build needed}. " +
		"5. action note.add, args {text: timeline row ok}. " +
		"6. action status.set, args {text: review}."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)

	tl := f.timelineOf(t, task.ID)
	if tl.Status != "review" {
		t.Errorf("timeline status = %q, want review", tl.Status)
	}
	if b, err := f.W.AdeTask.Board(ctx); err != nil {
		t.Fatalf("Board: %v", err)
	} else if !slices.ContainsFunc(b.Tasks, func(x adewire.Task) bool { return x.ID == task.ID && x.Status == "review" }) {
		t.Errorf("tasks %+v: want %s with status review", b.Tasks, task.ID)
	}
	want := map[string]string{"Plan": "done", "Build": "pending", "Review": "current"}
	for _, s := range tl.Steps {
		if want[s.Name] != s.Mark {
			t.Errorf("step %s mark = %q, want %q\n%s", s.Name, s.Mark, want[s.Name], tl.StepsText)
		}
	}
	kinds := make([]string, 0, len(tl.Events))
	for _, e := range tl.Events {
		kinds = append(kinds, e.Kind)
	}
	for _, k := range []string{"steps.set", "step.enter", "step.finish", "step.goto", "status.set"} {
		if !strings.Contains(strings.Join(kinds, " "), k) {
			t.Errorf("events %v lack %s", kinds, k)
		}
	}
	hs, err := f.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatalf("Handovers: %v", err)
	}
	if !slices.ContainsFunc(hs.Handovers, func(h adewire.Handover) bool { return strings.Contains(h.Body, "timeline row ok") }) {
		t.Errorf("handovers %+v lack the note", hs.Handovers)
	}
	f.requireCostUnder(t)
}

// TestAdeMailboxDelivery sends a message to a session mid-turn: it reaches the
// agent as one paste at the turn end, which starts a second turn and marks it delivered.
func TestAdeMailboxDelivery(t *testing.T) {
	f := newAdeFixture(t, nil)
	task := f.createTask(t, "Real mailbox")
	launch, mark := f.openOrchestrator(t, task, "feat/real-mailbox")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Run the shell command `sleep 12`, then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	time.Sleep(4 * time.Second)
	call := agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleOrchestrator}
	res, err := f.W.AdeBoard.SendMessage(ctx, call, launch.SessionID, "Reply with the single word PONG.", "")
	if err != nil {
		t.Fatalf("SendMessage: %v", err)
	}
	if len(res.Delivered) != 1 || len(res.Queued) != 0 {
		t.Fatalf("result = %+v, want delivered to the open session at its turn end", res)
	}
	f.waitTurns(t, mark, launch.TerminalID, 2)
	testx.WaitUntil(t, 15*time.Second, func() bool {
		for _, e := range f.timelineOf(t, task.ID).Events {
			if e.Kind == adewire.EventMessage && e.DeliveredAt > 0 {
				return true
			}
		}
		return false
	})
	f.requireCostUnder(t)
}
