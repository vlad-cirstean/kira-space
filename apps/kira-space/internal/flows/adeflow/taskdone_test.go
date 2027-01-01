package adeflow_test

import (
	"fmt"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

const tsScenario = "ade-task-status"

var tsMask = flowtest.Mask("id", "taskId", "at", "createdAt", "branchIds", "sessionId", "deliveredAt")

// Done is a flag: the orchestrator's last finish sets it, opening a step clears it, and the user
// marks done or reopens by hand without an event. Contract ade-task-status:
// tests/ui/ade-v2-task-done.spec.ts and tests/mobile/task-waiting.spec.ts read it.
func TestTaskDoneFlag(t *testing.T) {
	f := newTLFixture(t)
	b := tools(t, f.app)
	done := func() bool { return taskOf(t, board(t, f.app), f.task.ID).Done }
	step := func(text string, err error) {
		t.Helper()
		if err != nil {
			t.Fatalf("state call: %v (%s)", err, text)
		}
	}
	finish := func(name string) {
		t.Helper()
		step(b.EnterStep(ctx, f.orch, name))
		step(b.FinishStep(ctx, f.orch, agentmcp.FinishStepArgs{Outcome: "done"}))
	}

	if done() {
		t.Fatal("a new task is done")
	}
	step(b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "plan"}, {Name: "build"}}))
	finish("plan")
	if done() {
		t.Fatal("task done with a step still pending")
	}
	finish("build")
	if !done() {
		t.Fatal("task not done after the last finish")
	}
	f.app.Contract(t, tsScenario, "AdeTaskService.Board#done", taskOf(t, board(t, f.app), f.task.ID), tsMask)

	// Opening a step again clears the flag.
	step(b.EnterStep(ctx, f.orch, "build"))
	if done() {
		t.Fatal("step.enter left the task done")
	}
	finish("build")
	if !done() {
		t.Fatal("task not done after finishing again")
	}

	// By hand: no event, either way.
	events := len(f.timeline(t).Events)
	update := func(d bool) adewire.Task {
		t.Helper()
		args := adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Done: &d}}
		f.app.Contract(t, tsScenario, fmt.Sprintf("args:AdeTaskService.UpdateTask#done=%v", d), args)
		got, err := f.app.W.AdeTask.UpdateTask(ctx, args)
		if err != nil {
			t.Fatal(err)
		}
		return got
	}
	if got := update(false); got.Done || done() {
		t.Fatalf("Reopen left the task done: %+v", got)
	}
	if got := update(true); !got.Done || !done() {
		t.Fatalf("Mark done left the task open: %+v", got)
	}
	if got := len(f.timeline(t).Events); got != events {
		t.Fatalf("hand edits wrote %d events", got-events)
	}
}
