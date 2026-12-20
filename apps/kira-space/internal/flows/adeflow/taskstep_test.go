package adeflow_test

import (
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// A task shows the step its agent is on and a waiting line the owner can edit. Contract
// ade-task-step: tests/ui/ade-v2-task-step.spec.ts and tests/mobile/task-waiting.spec.ts read
// these.

const stepScenario = "ade-task-step"

func (f *tlFixture) expectLine(t *testing.T, step, waitingOn string) {
	t.Helper()
	tk := taskOf(t, board(t, f.app), f.task.ID)
	if tk.Step != step || tk.WaitingOn != waitingOn {
		t.Fatalf("task step = %q waiting on %q, want %q and %q", tk.Step, tk.WaitingOn, step, waitingOn)
	}
	if tl := f.timeline(t); tl.Current != step || tl.WaitingOn != waitingOn {
		t.Fatalf("timeline current = %q waiting on %q, want %q and %q", tl.Current, tl.WaitingOn, step, waitingOn)
	}
}

func TestTaskStepCell(t *testing.T) {
	f := newTLFixture(t)
	b := f.app.W.AdeBoard
	edit := func(waitingOn string) (adewire.Task, error) {
		return f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{WaitingOn: &waitingOn}})
	}

	// No steps: no step, no wait.
	f.expectLine(t, "", "")
	f.app.Contract(t, stepScenario, "AdeTaskService.Board#noSteps", taskOf(t, board(t, f.app), f.task.ID), tsMask)

	// The step the orchestrator entered is the task's step.
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Plan"}, {Name: "Build"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Plan"); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "Plan", "")
	f.app.Contract(t, stepScenario, "AdeTaskService.Board#plan", taskOf(t, board(t, f.app), f.task.ID), tsMask)

	// The owner edits the waiting line by hand: a waiting.set event by the user.
	args := adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{WaitingOn: new("legal sign-off")}}
	f.app.Contract(t, stepScenario, "args:AdeTaskService.UpdateTask", args)
	edited, err := f.app.W.AdeTask.UpdateTask(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	if edited.WaitingOn != "legal sign-off" || edited.Step != "Plan" {
		t.Fatalf("edited = step %q waiting on %q, want Plan and legal sign-off", edited.Step, edited.WaitingOn)
	}
	f.app.Contract(t, stepScenario, "AdeTaskService.UpdateTask#waiting", edited, tsMask)
	f.expectLine(t, "Plan", "legal sign-off")
	events := f.timeline(t).Events
	if last := events[len(events)-1]; last.Kind != adewire.EventWaitingSet || last.Actor.Role != "user" || last.WaitingOn != "legal sign-off" {
		t.Fatalf("newest event = %+v, want the user's waiting.set", last)
	}

	// Moving on changes the step, finishing the current step clears it.
	if _, err := b.EnterStep(ctx, f.orch, "Build"); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "Build", "legal sign-off")
	if _, err := b.FinishStep(ctx, f.orch, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "", "legal sign-off")

	// The orchestrator's line replaces the user's; empty clears it.
	if err := b.SetWaiting(ctx, f.orch, "CI on api", ""); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "", "CI on api")
	if err := b.SetWaiting(ctx, f.orch, "", ""); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "", "")
	if _, err := edit("   "); err != nil {
		t.Fatalf("an empty hand edit clears the wait: %v", err)
	}

	// Limit 40 runes and one line, for the agent and the user; a refusal gives the limit, the
	// length and the text.
	long := func(n int) string { return strings.Repeat("é", n) }
	if err := b.SetWaiting(ctx, f.orch, long(41), ""); err == nil || !strings.Contains(err.Error(), "waitingOn is 41 characters, at most 40: ") {
		t.Fatalf("41 runes err = %v, want length and text", err)
	}
	if err := b.SetWaiting(ctx, f.orch, "a\nb", ""); err == nil {
		t.Error("two lines accepted by the agent")
	}
	for name, v := range map[string]string{"41 runes": long(41), "two lines": "a\nb"} {
		if _, err := edit(v); err == nil {
			t.Errorf("hand edit with %s accepted", name)
		}
	}
	if _, err := edit(long(40)); err != nil {
		t.Fatalf("limit exactly: %v", err)
	}
	f.app.Contract(t, stepScenario, "State#tooLong", b.SetWaiting(ctx, f.orch, long(41), "").Error())
	if _, err := edit(""); err != nil {
		t.Fatal(err)
	}

	// A status.set event from before waiting.set still supplies the wait; no status text anywhere.
	if err := f.app.W.Repos.AdeTasks.AppendEvent(model.AdeTaskEvent{
		ID: "legacy-status", TaskID: f.task.ID, At: time.Now().UnixMilli(), Kind: model.AdeEventStatusSet,
		ActorRole: model.AdeActorOrchestrator, Data: `{"status":"old","waitingOn":"vendor"}`,
	}); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "", "vendor")
	tl := f.timeline(t)
	if last := tl.Events[len(tl.Events)-1]; last.Kind != adewire.EventStatusSet || last.Status != "old" {
		t.Fatalf("newest event = %+v, want the legacy status.set kept on the timeline", last)
	}
	f.app.Contract(t, stepScenario, "Timeline#legacy", tl, tsMask)
}

// A step agent sets only its own wait: it shows on its session row, never on the task.
func TestAgentOwnWaiting(t *testing.T) {
	f, _, stepID := stopGateFixture(t)
	b := f.app.W.AdeBoard
	if err := b.SetWaiting(ctx, f.orch, "the customer", ""); err != nil {
		t.Fatal(err)
	}
	if err := b.SetWaiting(ctx, f.step, "CI", ""); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "", "the customer")
	res, err := f.app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var row adewire.Session
	for _, s := range res.Sessions {
		if s.ID == stepID {
			row = s
		}
	}
	if row.WaitingOn != "CI" {
		t.Fatalf("session row waiting on %q, want CI", row.WaitingOn)
	}
	f.app.Contract(t, stepScenario, "AdeTaskService.Sessions#stepWaiting", row, tsMask)
	if ev := lastEvent(t, f, adewire.EventWaitingSet); ev.Actor.Role != "step" || ev.Actor.SessionID != stepID {
		t.Errorf("waiting actor = %+v, want the step session", ev.Actor)
	}

	// A step actor with no session has no row to show the wait on.
	noSession := f.step
	noSession.SessionID = ""
	if err := b.SetWaiting(ctx, noSession, "CI", ""); err == nil {
		t.Fatal("a step actor without a session set a wait")
	}

	// A step agent finishes as failed with no reason; it forwards to the orchestrator and the done
	// flag stays.
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship"}, {Name: "Review"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}
	if _, err := b.FinishStep(ctx, f.step, agentmcp.FinishStepArgs{Outcome: "failed"}); err != nil {
		t.Fatal(err)
	}
	b.OnStop(stepID)
	if n := len(finishMessages(t, f)); n != 1 {
		t.Fatalf("%d finish messages, want 1", n)
	}
	if taskOf(t, board(t, f.app), f.task.ID).Done {
		t.Fatal("a step agent's finish marked the task done")
	}
}
