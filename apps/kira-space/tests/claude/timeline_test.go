package claude

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestAdeTimelineActions drives the state timeline actions from a task's TUI orchestrator: the
// list, an enter, a finish, a goto with a reason, a status, a note and a message to the parent
// task.
func TestAdeTimelineActions(t *testing.T) {
	f := newAdeFixture(t, nil)
	parent := f.createTask(t, "Real parent")
	spawner := f.agentTools(t, testseam.AgentGrantArgs{TaskID: parent.ID, Role: agentmcp.RoleOrchestrator, Spawn: true})
	var child agentmcp.CreateTaskResult
	callTool(t, spawner, "create_task", agentmcp.CreateTaskArgs{Title: "Real timeline", Brief: "Wait for instructions.", Repos: []agentmcp.CreateTaskRepo{{Repo: "api"}}}, &child)
	if child.TaskID == "" {
		t.Fatalf("SpawnTask = %+v", child)
	}
	task := adewire.Task{ID: child.TaskID}
	launch, mark := f.openOrchestrator(t, task, "feat/real-timeline")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Call the state tool once per line, in order, then reply done. " +
		"1. action steps.set, args {steps: [{name: Plan}, {name: Build, onFail: Plan}, {name: Review}]}. " +
		"2. action step.enter, args {name: Plan}. " +
		"3. action step.finish, args {status: done}. " +
		"4. action step.goto, args {to: Review, reason: no build needed}. " +
		"5. action note.add, args {text: timeline row ok}. " +
		"6. action status.set, args {text: review}. " +
		"7. action message.send, args {to: parent, text: hello parent}."}); err != nil {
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
	if !slices.ContainsFunc(f.timelineOf(t, parent.ID).Events, func(e adewire.TimelineEvent) bool {
		return e.Kind == adewire.EventMessage && e.From == "child:"+task.ID && strings.Contains(e.Text, "hello parent")
	}) {
		t.Error("the parent's timeline lacks the child's message")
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
// agent as one paste at the turn end, which starts a second turn and marks it delivered once the
// prompt hook reports its ref. A message folded into a launch is delivered the same way.
func TestAdeMailboxDelivery(t *testing.T) {
	f := newAdeFixture(t, nil)
	task := f.createTask(t, "Real mailbox")
	launch, mark := f.openOrchestrator(t, task, "feat/real-mailbox")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Run the shell command `sleep 12`, then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	time.Sleep(4 * time.Second)
	sender := f.agentTools(t, testseam.AgentGrantArgs{TaskID: task.ID, Role: agentmcp.RoleOrchestrator})
	res := callState(t, sender, "message.send", map[string]any{"to": launch.SessionID, "text": "Reply with the single word PONG."})
	// Done is delivered; a queued message reads pending.
	if res.Status != agentmcp.StatusDone {
		t.Fatalf("result = %+v, want delivered to the open session at its turn end", res)
	}
	if s := f.mailState(t, task.ID); s != adewire.MailQueued {
		t.Fatalf("mid-turn message = %s, want queued", s)
	}
	f.waitTurns(t, mark, launch.TerminalID, 2)
	f.waitDelivered(t, task.ID)

	folded := f.createTask(t, "Real folded mail")
	sender = f.agentTools(t, testseam.AgentGrantArgs{TaskID: folded.ID, Role: agentmcp.RoleOrchestrator})
	callState(t, sender, "message.send", map[string]any{"to": "orchestrator", "text": "Reply with the single word PONG."})
	launch, mark = f.openOrchestrator(t, folded, "feat/real-mailfold")
	if s := f.mailState(t, folded.ID); s == adewire.MailQueued {
		t.Fatal("the launch left its mail queued")
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)
	f.waitDelivered(t, folded.ID)
	f.requireCostUnder(t)
}

// mailState is the delivery state of the task's only message.
func (f *adeFixture) mailState(t *testing.T, taskID string) string {
	t.Helper()
	for _, e := range f.timelineOf(t, taskID).Events {
		if e.Kind == adewire.EventMessage {
			return e.MailState
		}
	}
	t.Fatalf("task %s has no message", taskID)
	return ""
}

func (f *adeFixture) waitDelivered(t *testing.T, taskID string) {
	t.Helper()
	testx.WaitUntil(t, 15*time.Second, func() bool { return f.mailState(t, taskID) == adewire.MailDelivered })
}
