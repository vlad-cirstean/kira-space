package adeflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
)

// A task shows the step its agent is on and one status the orchestrator sets and the owner can
// edit. Contract ade-task-step: tests/ui/ade-v2-task-step.spec.ts and
// tests/mobile/task-status.spec.ts read these.

const stepScenario = "ade-task-step"

func (f *tlFixture) expectLine(t *testing.T, step, status string) {
	t.Helper()
	tk := taskOf(t, board(t, f.app), f.task.ID)
	if tk.Step != step || tk.Status != status {
		t.Fatalf("task step = %q status %q, want %q and %q", tk.Step, tk.Status, step, status)
	}
	if tl := f.timeline(t); tl.Current != step || tl.Status != status {
		t.Fatalf("timeline current = %q status %q, want %q and %q", tl.Current, tl.Status, step, status)
	}
}

func TestTaskStepCell(t *testing.T) {
	f := newTLFixture(t)
	b := tools(t, f.app)
	edit := func(status string) (adewire.Task, error) {
		return f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Status: &status}})
	}

	// No steps: no step, no status.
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

	// The orchestrator sets the status.
	if err := b.SetStatus(ctx, f.orch, " review ", "diff is ready"); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "Plan", "review")
	f.app.Contract(t, stepScenario, "AdeTaskService.Board#status", taskOf(t, board(t, f.app), f.task.ID), tsMask)

	// The owner edits it by hand: a status.set event by the user. Newest wins.
	args := adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Status: new("legal sign-off")}}
	f.app.Contract(t, stepScenario, "args:AdeTaskService.UpdateTask", args)
	edited, err := f.app.W.AdeTask.UpdateTask(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	if edited.Status != "legal sign-off" || edited.Step != "Plan" {
		t.Fatalf("edited = step %q status %q, want Plan and legal sign-off", edited.Step, edited.Status)
	}
	f.app.Contract(t, stepScenario, "AdeTaskService.UpdateTask#status", edited, tsMask)
	f.expectLine(t, "Plan", "legal sign-off")
	events := f.timeline(t).Events
	if last := events[len(events)-1]; last.Kind != adewire.EventStatusSet || last.Actor.Role != "user" || last.Text != "legal sign-off" {
		t.Fatalf("newest event = %+v, want the user's status.set", last)
	}

	// Moving on changes the step, finishing the current step clears it; neither touches the status.
	if _, err := b.EnterStep(ctx, f.orch, "Build"); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "Build", "legal sign-off")
	if _, err := b.FinishStep(ctx, f.orch, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "", "legal sign-off")

	// The orchestrator's status replaces the user's; empty clears it.
	if err := b.SetStatus(ctx, f.orch, "CI on api", ""); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "", "CI on api")
	if err := b.SetStatus(ctx, f.orch, "", ""); err != nil {
		t.Fatal(err)
	}
	f.expectLine(t, "", "")
	if _, err := edit("   "); err != nil {
		t.Fatalf("an empty hand edit clears the status: %v", err)
	}

	// Limit 20 code points and one line, for the agent and the user; a refusal gives the length,
	// the limit and the text and stores nothing.
	long := func(n int) string { return strings.Repeat("é", n) }
	if _, err := edit(long(20)); err != nil {
		t.Fatalf("limit exactly: %v", err)
	}
	want := `text is 21 characters, at most 20: "` + long(21) + `".`
	if err := b.SetStatus(ctx, f.orch, long(21), ""); err == nil || err.Error() != want {
		t.Fatalf("21 runes err = %v, want %q", err, want)
	}
	if err := b.SetStatus(ctx, f.orch, "a\nb", ""); err == nil || err.Error() != "text is one line." {
		t.Fatalf("two lines err = %v", err)
	}
	for name, v := range map[string]string{"21 runes": long(21), "two lines": "a\nb"} {
		if _, err := edit(v); err == nil {
			t.Errorf("hand edit with %s accepted", name)
		}
	}
	f.expectLine(t, "", long(20))
	f.app.Contract(t, stepScenario, "State#tooLong", b.SetStatus(ctx, f.orch, long(21), "").Error())
	if _, err := edit(""); err != nil {
		t.Fatal(err)
	}
}

// Only the orchestrator has a status: a step agent's call sets nothing on the task or its session.
func TestAgentStatusRefused(t *testing.T) {
	f, _, stepID := stopGateFixture(t)
	b := tools(t, f.app)
	if err := b.SetStatus(ctx, f.orch, "question", ""); err != nil {
		t.Fatal(err)
	}
	err := b.SetStatus(ctx, f.step, "CI", "")
	if err == nil || !strings.Contains(err.Error(), "status.set is for the orchestrator") {
		t.Fatalf("step agent status err = %v", err)
	}
	f.expectLine(t, "", "question")
	if ev := lastEvent(t, f, adewire.EventStatusSet); ev.Actor.Role != "orchestrator" || ev.Text != "question" {
		t.Errorf("newest status event = %+v, want the orchestrator's", ev)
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
