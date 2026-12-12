package adeflow_test

import (
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// task timeline. Contract ade-timeline: tests/ui/ade-v2-timeline.spec.ts and
// tests/mobile/timeline.spec.ts read these.

const tlScenario = "ade-timeline"

var tlMask = flowharness.Mask("id", "taskId", "at", "deliveredAt", "sessionId")

type tlFixture struct {
	app  *flowharness.App
	task adewire.Task
	orch agentmcp.SpaceCall
	step agentmcp.SpaceCall
}

func newTLFixture(t *testing.T) *tlFixture { return newTLFixtureWith(t, nil) }

// newTLFixtureWith boots the app with the fake agent's per-key actions.
func newTLFixtureWith(t *testing.T, actions map[string][]fakeagent.Action) *tlFixture {
	t.Helper()
	app := flowharness.New(t)
	if actions != nil {
		claude(app, actions)
	}
	saveWorkflow(t, app, "manual", flowYAML("manual", "  - id: ship\n    name: Ship\n    kind: manual\n"))
	task := createTask(t, app, "Ship login", "manual")
	return &tlFixture{
		app: app, task: task,
		orch: agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleOrchestrator},
		step: agentmcp.SpaceCall{TaskID: task.ID, StepID: "build"},
	}
}

func (f *tlFixture) timeline(t *testing.T) adewire.TaskTimeline {
	t.Helper()
	tl, err := f.app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: f.task.ID})
	if err != nil {
		t.Fatalf("Timeline: %v", err)
	}
	return tl
}

func (f *tlFixture) mustText(t *testing.T, text string, err error) string {
	t.Helper()
	if err != nil {
		t.Fatalf("state call: %v", err)
	}
	return text
}

func stepRow(t *testing.T, tl adewire.TaskTimeline, name string) adewire.TimelineStep {
	t.Helper()
	for _, s := range tl.Steps {
		if s.Name == name {
			return s
		}
	}
	t.Fatalf("no step %q in %+v", name, tl.Steps)
	return adewire.TimelineStep{}
}

func TestTaskTimeline(t *testing.T) {
	f := newTLFixture(t)
	b := f.app.W.AdeBoard
	var replies []string

	text, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "plan"}, {Name: "build", OnFail: "plan"}, {Name: "review"}})
	replies = append(replies, f.mustText(t, text, err))
	if want := "[ ] 1 plan\n[ ] 2 build  (if fails: plan)\n[ ] 3 review"; replies[0] != want {
		t.Fatalf("steps.set reply = %q, want %q", replies[0], want)
	}
	text, err = b.EnterStep(ctx, f.orch, "plan")
	replies = append(replies, f.mustText(t, text, err))
	if !strings.HasPrefix(replies[1], "[>] 1 plan") {
		t.Fatalf("step.enter reply = %q", replies[1])
	}
	// The first enter moves the task to the default step status.
	if got := f.timeline(t).StatusID; got == "" {
		t.Fatalf("status after first enter is empty, want the default step status")
	}

	text, err = b.FinishStep(ctx, f.orch, agentmcp.FinishStepArgs{Outcome: "done"})
	replies = append(replies, f.mustText(t, text, err))
	text, err = b.EnterStep(ctx, f.orch, "build")
	replies = append(replies, f.mustText(t, text, err))
	text, err = b.FinishStep(ctx, f.orch, agentmcp.FinishStepArgs{Outcome: "failed", Reason: "tests red"})
	replies = append(replies, f.mustText(t, text, err))
	text, err = b.GotoStep(ctx, f.orch, "plan", "rethink the approach")
	replies = append(replies, f.mustText(t, text, err))
	text, err = b.EnterStep(ctx, f.orch, "build")
	replies = append(replies, f.mustText(t, text, err))

	tl := f.timeline(t)
	if s := stepRow(t, tl, "build"); s.Repeats != 2 || s.Mark != adewire.MarkCurrent {
		t.Fatalf("build = %+v, want current with 2 repeats", s)
	}
	if s := stepRow(t, tl, "plan"); s.Mark != adewire.MarkDone {
		t.Fatalf("plan = %+v, want done", s)
	}

	text, err = b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "plan"}, {Name: "build", OnFail: "plan"}, {Name: "review"}, {Name: "docs"}})
	replies = append(replies, f.mustText(t, text, err))
	if s := stepRow(t, f.timeline(t), "docs"); s.Mark != adewire.MarkAdded {
		t.Fatalf("docs = %+v, want added", s)
	}

	// An unknown status is invalid and names the valid ones.
	_, err = b.SetStatus(ctx, f.orch, "no-such-status", "")
	if err == nil || !strings.Contains(err.Error(), "Valid:") {
		t.Fatalf("SetStatus unknown = %v, want a ToolError listing valid statuses", err)
	}
	f.app.Contract(t, tlScenario, "State#invalidStatus", err.Error())

	// Notes and a message from a step agent.
	if err := b.RecordNote(ctx, f.step, "build notes: tests are red on login"); err != nil {
		t.Fatalf("RecordNote: %v", err)
	}
	res, err := b.SendMessage(ctx, f.step, "orchestrator", "build is red, need a plan change")
	if err != nil {
		t.Fatalf("SendMessage to orchestrator: %v", err)
	}
	// No orchestrator session is open: the message waits.
	if len(res.Queued) != 1 || res.Queued[0] != "orchestrator" || len(res.Delivered) != 0 {
		t.Fatalf("message result = %+v, want queued for orchestrator", res)
	}
	f.app.Contract(t, tlScenario, "Mail#queued", res)

	// Messages to the user make the task need the user until the orchestrator or user acts.
	if _, err := b.SendMessage(ctx, f.orch, "user", "Which login flow do you want?"); err != nil {
		t.Fatalf("SendMessage to user: %v", err)
	}
	if !f.timeline(t).NeedsYou {
		t.Fatal("needsYou = false after a message to the user")
	}
	f.app.Contract(t, tlScenario, "Task#needsYou", taskByID(t, f.app, f.task.ID).NeedsYou)

	if _, err := b.SendMessage(ctx, f.orch, "nobody-here", "hi"); err == nil || !strings.Contains(err.Error(), "Recipients:") {
		t.Fatalf("SendMessage unknown = %v, want a ToolError naming recipients", err)
	}

	// build failed, so its declared route is plan; entering review is allowed and shows off route,
	// with no reason.
	text, err = b.EnterStep(ctx, f.orch, "review")
	replies = append(replies, f.mustText(t, text, err))
	var off *adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventStepEnter && e.Step == "review" && e.OffRoute {
			e := e
			off = &e
		}
	}
	if off == nil || off.Reason != "" {
		t.Fatalf("review enter = %+v, want off route without a reason", off)
	}

	// A skip needs a reason; a skipped step does not become current.
	text, err = b.FinishStep(ctx, f.orch, agentmcp.FinishStepArgs{Name: "docs", Outcome: "skipped", Reason: "no docs change"})
	replies = append(replies, f.mustText(t, text, err))
	if s := stepRow(t, f.timeline(t), "docs"); s.Mark != adewire.MarkSkipped {
		t.Fatalf("docs = %+v, want skipped", s)
	}

	text, err = b.FinishStep(ctx, f.orch, agentmcp.FinishStepArgs{Outcome: "done"})
	replies = append(replies, f.mustText(t, text, err))
	if last := replies[len(replies)-1]; !strings.Contains(last, "[x] 3 review") {
		t.Fatalf("finish reply = %q, want review done", last)
	}

	// status.set by name resolves to the id.
	statuses := board(t, f.app).Statuses
	if len(statuses) == 0 {
		t.Fatal("board has no statuses")
	}
	got, err := b.SetStatus(ctx, f.orch, strings.ToUpper(statuses[0].Name), "by name")
	if err != nil || got.ID != statuses[0].ID {
		t.Fatalf("SetStatus by name = %+v, %v, want %s", got, err, statuses[0].ID)
	}
	f.app.Contract(t, tlScenario, "State#statusByName", got)
	for i, r := range replies {
		f.app.Contract(t, tlScenario, "State#reply["+strconv.Itoa(i)+"]", r)
	}

	final := f.timeline(t)
	if final.StepsText == "" || final.StepsText != strings.TrimSpace(final.StepsText) {
		t.Fatalf("stepsText = %q", final.StepsText)
	}
	f.app.Contract(t, tlScenario, "TaskTimeline", final, tlMask)
}
