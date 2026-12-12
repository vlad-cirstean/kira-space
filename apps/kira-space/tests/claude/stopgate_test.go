package claude

import (
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// allowDraft lets the step session write its draft and call state unasked.
var allowDraft = map[string]string{".claude/settings.json": `{"permissions":{"allow":["Bash","Write","Edit","mcp__kira-space__state"]}}` + "\n"}

// TestAdeStopGate stops a step session with its step open: Kira answers the Stop with the gate, the
// agent finishes the step, and the orchestrator receives one forwarded message with the finish.
func TestAdeStopGate(t *testing.T) {
	t.Setenv("ANTHROPIC_MODEL", "sonnet")
	f := newAdeFixture(t, allowDraft)
	task := f.orchestratorTask(t, "Real stop gate")
	orch, orchMark := f.openOrchestrator(t, task, "feat/real-stop-gate")
	// An orchestrator that has not yet ended a turn is not idle, so give it one.
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: orch.SessionID, Message: "Reply with the single word ready."}); err != nil {
		t.Fatalf("Send to the orchestrator: %v", err)
	}
	f.waitTurns(t, orchMark, orch.TerminalID, 1)
	board := f.W.AdeBoard
	call := agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleOrchestrator}
	if _, err := board.SetSteps(ctx, call, []agentmcp.StepEntry{{Name: "Work"}}); err != nil {
		t.Fatalf("SetSteps: %v", err)
	}
	if _, err := board.EnterStep(ctx, call, "Work"); err != nil {
		t.Fatalf("EnterStep: %v", err)
	}

	launch, err := f.W.AdeTask.LaunchStep(ctx, adewire.LaunchStepArgs{TaskID: task.ID})
	if err != nil {
		t.Fatal(err)
	}
	f.seedClaudeJSON(t, f.repo.Dir, launch.Cwd)
	mark := f.Events.Mark()
	if _, err := f.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: launch.TerminalID, WindowKey: window, Cwd: launch.Cwd, Cols: 120, Rows: 40,
		Command: launch.Command, LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = f.W.Terminal.Close(terminal.CloseArgs{TerminalID: launch.TerminalID}) })
	f.waitAgentEvent(t, mark, launch.TerminalID, "SessionStart", 60*time.Second)
	time.Sleep(2 * time.Second)

	// The agent is told only to reply; the gate is what makes it finish the step.
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Reply with the single word hi."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	finished := func() bool {
		for _, e := range f.timelineOf(t, task.ID).Events {
			if e.Kind == adewire.EventStepFinish && e.Actor.SessionID == launch.SessionID {
				return true
			}
		}
		return false
	}
	for deadline := time.Now().Add(3 * time.Minute); !finished(); time.Sleep(2 * time.Second) {
		if time.Now().After(deadline) {
			t.Fatalf("the step was never finished; timeline %+v\nhook events %+v", f.timelineOf(t, task.ID).Events, f.agentEvents(t, mark, launch.TerminalID))
		}
	}
	forwarded := func() []adewire.TimelineEvent {
		var out []adewire.TimelineEvent
		for _, e := range f.timelineOf(t, task.ID).Events {
			if e.Kind == adewire.EventMessage && e.FinishOf != "" {
				out = append(out, e)
			}
		}
		return out
	}
	for deadline := time.Now().Add(2 * time.Minute); len(forwarded()) == 0; time.Sleep(2 * time.Second) {
		if time.Now().After(deadline) {
			t.Fatalf("no finish was forwarded; timeline %+v\nhook events %+v", f.timelineOf(t, task.ID).Events, f.agentEvents(t, mark, launch.TerminalID))
		}
	}
	if got := forwarded(); len(got) != 1 || !strings.Contains(got[0].Text, "Step Work finished") {
		t.Fatalf("forwarded = %+v, want one finish of Work", got)
	}
	// The orchestrator is idle, so the message is pasted at once and starts its second turn.
	f.waitTurns(t, orchMark, orch.TerminalID, 2)
	f.requireCostUnder(t)
}
