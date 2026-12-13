package adeflow_test

import (
	"fmt"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// A task's status is free text: the newest status event. Contract ade-task-status:
// tests/ui/ade-v2-task-status.spec.ts and tests/mobile/task-status.spec.ts read these.

const tsScenario = "ade-task-status"

var tsMask = flowharness.Mask("id", "taskId", "at", "createdAt", "branchIds", "sessionId", "deliveredAt")

func (f *tlFixture) status(t *testing.T) (string, string) {
	t.Helper()
	tk := taskOf(t, board(t, f.app), f.task.ID)
	return tk.Status, tk.WaitingOn
}

func (f *tlFixture) expectStatus(t *testing.T, status, waitingOn string) {
	t.Helper()
	if s, w := f.status(t); s != status || w != waitingOn {
		t.Fatalf("task status = %q waiting on %q, want %q and %q", s, w, status, waitingOn)
	}
	if tl := f.timeline(t); tl.Status != status || tl.WaitingOn != waitingOn {
		t.Fatalf("timeline status = %q waiting on %q, want %q and %q", tl.Status, tl.WaitingOn, status, waitingOn)
	}
}

func TestTaskStatusText(t *testing.T) {
	f := newTLFixture(t)
	b := f.app.W.AdeTask
	set := func(status, waitingOn string) error {
		return f.app.W.AdeBoard.SetStatus(ctx, f.orch, status, waitingOn, "")
	}
	edit := func(status, waitingOn *string) (adewire.Task, error) {
		return b.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Status: status, WaitingOn: waitingOn}})
	}

	// No event: no text, the UI shows "new".
	f.expectStatus(t, "", "")
	f.app.Contract(t, tsScenario, "AdeTaskService.Board#noEvents", taskOf(t, board(t, f.app), f.task.ID), tsMask)

	if err := set("reviewing", "the customer's reply"); err != nil {
		t.Fatal(err)
	}
	f.expectStatus(t, "reviewing", "the customer's reply")
	f.app.Contract(t, tsScenario, "AdeTaskService.Board#orchestrator", taskOf(t, board(t, f.app), f.task.ID), tsMask)

	// The next event without a waiting line clears it.
	if err := set("done", ""); err != nil {
		t.Fatal(err)
	}
	f.expectStatus(t, "done", "")

	// A hand edit appends the same event as the user.
	args := adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Status: new("blocked"), WaitingOn: new("legal")}}
	f.app.Contract(t, tsScenario, "args:AdeTaskService.UpdateTask", args)
	edited, err := b.UpdateTask(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	if edited.Status != "blocked" || edited.WaitingOn != "legal" {
		t.Fatalf("edited = %q / %q, want blocked / legal", edited.Status, edited.WaitingOn)
	}
	f.app.Contract(t, tsScenario, "AdeTaskService.UpdateTask#edited", edited, tsMask)
	f.expectStatus(t, "blocked", "legal")
	events := f.timeline(t).Events
	last := events[len(events)-1]
	if last.Kind != adewire.EventStatusSet || last.Actor.Role != "user" || last.Status != "blocked" {
		t.Fatalf("newest event = %+v, want the user's status.set", last)
	}

	// Only the waiting line changes: the status text stays.
	if _, err := edit(nil, new("")); err != nil {
		t.Fatal(err)
	}
	f.expectStatus(t, "blocked", "")

	// Limits in runes: 20 for the status, 40 for the waiting line, one line, no empty hand edit.
	long := func(n int) string { return strings.Repeat("é", n) }
	for name, err := range map[string]error{
		"orchestrator 21 runes":   set(long(21), ""),
		"orchestrator waiting 41": set("ok", long(41)),
		"orchestrator two lines":  set("a\nb", ""),
		"orchestrator empty":      set(" ", ""),
	} {
		if err == nil {
			t.Errorf("%s accepted", name)
		}
	}
	for name, p := range map[string][2]*string{
		"edit 21 runes":   {new(long(21)), new("")},
		"edit waiting 41": {new("ok"), new(long(41))},
		"edit empty":      {new("  "), new("")},
	} {
		if _, err := edit(p[0], p[1]); err == nil {
			t.Errorf("%s accepted", name)
		}
	}
	if _, err := edit(new(long(20)), new(long(40))); err != nil {
		t.Fatalf("limits exactly: %v", err)
	}
	f.app.Contract(t, tsScenario, "State#tooLong", set(long(21), "").Error())
}

// Done is a flag: the orchestrator's last finish sets it, opening a step clears it, and the user
// marks done or reopens by hand without an event. Contract ade-task-status.
func TestTaskDoneFlag(t *testing.T) {
	f := newTLFixture(t)
	b := f.app.W.AdeBoard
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
