package adeflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// stop gate and finish forwarding. Contract ade-stop-gate: tests/claude TestAdeStopGate reads the
// same texts.

const gateScenario = "ade-stop-gate"

// stopGateFixture is a task with open TUI sessions for its orchestrator and a "Ship" step agent.
func stopGateFixture(t *testing.T) (f *tlFixture, orchID, stepID string) {
	t.Helper()
	f = newTLFixture(t)
	for _, rec := range []model.AdeSession{
		{ID: "orch-1", Mode: model.AdeSessionModeTUI, State: model.AdeSessionStateRunning, TaskID: f.task.ID, Cwd: f.app.Work},
		{ID: "step-1", Mode: model.AdeSessionModeTUI, State: model.AdeSessionStateRunning, TaskID: f.task.ID, StepID: "ship", RunID: "run-1", Cwd: f.app.Work},
	} {
		if err := f.app.W.Repos.AdeSessions.InsertTUI(rec); err != nil {
			t.Fatalf("InsertTUI %s: %v", rec.ID, err)
		}
	}
	f.step = agentmcp.SpaceCall{TaskID: f.task.ID, StepID: "ship", SessionID: "step-1", Role: agentmcp.RoleStep}
	return f, "orch-1", "step-1"
}

func finishMessages(t *testing.T, f *tlFixture) []adewire.TimelineEvent {
	t.Helper()
	var out []adewire.TimelineEvent
	for _, e := range messageEvents(t, f) {
		if e.FinishOf != "" {
			out = append(out, e)
		}
	}
	return out
}

func TestStopGate(t *testing.T) {
	f, orch, step := stopGateFixture(t)
	b := f.app.W.AdeBoard

	// No step list yet: nothing gates.
	if got := b.OnStop(step); got != "" {
		t.Fatalf("OnStop before steps = %q, want none", got)
	}
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship", Goal: "Login form works"}, {Name: "review"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}
	if _, err := b.SetSteps(ctx, f.step, []agentmcp.StepEntry{{Name: "wire form"}, {Name: "validate"}}); err != nil {
		t.Fatal(err)
	}

	gate := b.OnStop(step)
	for _, want := range []string{"Ship", "Login form works", "wire form", "validate", "handovers/draft-ship.md", "state step.finish"} {
		if !strings.Contains(gate, want) {
			t.Fatalf("gate = %q, want it to contain %q", gate, want)
		}
	}
	f.app.Contract(t, gateScenario, "Gate#open", gate)
	if got := b.OnStop(orch); got != "" {
		t.Fatalf("orchestrator gated: %q", got)
	}
	if n := len(finishMessages(t, f)); n != 0 {
		t.Fatalf("%d finish messages before the step finished", n)
	}

	// Finish, then stop: one forward, and a second stop adds none.
	if _, err := b.FinishStep(ctx, f.step, agentmcp.FinishStepArgs{Outcome: "done", Reason: "form wired"}); err != nil {
		t.Fatal(err)
	}
	if got := b.OnStop(step); got != "" {
		t.Fatalf("OnStop after finish = %q, want none", got)
	}
	b.OnStop(step)
	msgs := finishMessages(t, f)
	if len(msgs) != 1 || msgs[0].Actor.SessionID != step || !strings.Contains(msgs[0].Text, "Step Ship finished: done (form wired)") ||
		!strings.Contains(msgs[0].Text, "step.decide") {
		t.Fatalf("finish messages = %+v, want one from the step session", msgs)
	}
	f.app.Contract(t, gateScenario, "Forward#finished", msgs[0].Text)
}
