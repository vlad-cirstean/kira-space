package adeflow_test

import (
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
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
	task := createTask(t, app, "Ship login")
	return &tlFixture{
		app: app, task: task,
		orch: agentmcp.SpaceCall{TaskID: task.ID, Role: agentmcp.RoleOrchestrator},
		step: agentmcp.SpaceCall{TaskID: task.ID, StepID: "build"},
	}
}

// waitAgentStarted waits for the agent's session.start fact, which the fact queue writes after the
// launch returns; a contract read before it would race it.
func (f *tlFixture) waitAgentStarted(t *testing.T, agent string) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool {
		return slices.ContainsFunc(f.timeline(t).Events, func(e adewire.TimelineEvent) bool {
			return e.Kind == adewire.EventSessionStart && e.Agent == agent
		})
	})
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
	// Entering a step sets no status: Kira applies none by itself.
	if got := f.timeline(t).Status; got != "" {
		t.Fatalf("status after first enter = %q, want none", got)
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

	// Notes and a message from a step agent.
	if err := b.RecordNote(ctx, f.step, "build notes: tests are red on login"); err != nil {
		t.Fatalf("RecordNote: %v", err)
	}
	res, err := b.SendMessage(ctx, f.step, "orchestrator", "build is red, need a plan change", "")
	if err != nil {
		t.Fatalf("SendMessage to orchestrator: %v", err)
	}
	// No orchestrator session is open: the message waits.
	if len(res.Queued) != 1 || res.Queued[0] != "orchestrator" || len(res.Delivered) != 0 {
		t.Fatalf("message result = %+v, want queued for orchestrator", res)
	}
	f.app.Contract(t, tlScenario, "Mail#queued", res)

	// Messages to the user make the task need the user until the orchestrator or user acts.
	if _, err := b.SendMessage(ctx, f.orch, "user", "Which login flow do you want?", ""); err != nil {
		t.Fatalf("SendMessage to user: %v", err)
	}
	if !f.timeline(t).NeedsYou {
		t.Fatal("needsYou = false after a message to the user")
	}
	f.app.Contract(t, tlScenario, "Task#needsYou", taskByID(t, f.app, f.task.ID).NeedsYou)

	if _, err := b.SendMessage(ctx, f.orch, "nobody-here", "hi", ""); err == nil || !strings.Contains(err.Error(), "Recipients:") {
		t.Fatalf("SendMessage unknown = %v, want a ToolError naming recipients", err)
	}

	// A branch goes only with a message to the user and must name one of the task's branches.
	if _, err := b.SendMessage(ctx, f.orch, "orchestrator", "hi", "feat/x"); err == nil || !strings.Contains(err.Error(), "to: user") {
		t.Fatalf("branch to the orchestrator = %v, want a ToolError", err)
	}
	if _, err := b.SendMessage(ctx, f.orch, "user", "review it", "no-such-branch"); err == nil || !strings.Contains(err.Error(), "no branch named") {
		t.Fatalf("unknown branch = %v, want a ToolError", err)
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

	if err := b.SetStatus(ctx, f.orch, "reviewing", "", "by name"); err != nil {
		t.Fatalf("SetStatus = %v", err)
	}
	if got := f.timeline(t).Status; got != "reviewing" {
		t.Fatalf("status = %q, want reviewing", got)
	}
	for i, r := range replies {
		f.app.Contract(t, tlScenario, "State#reply["+strconv.Itoa(i)+"]", r)
	}

	final := f.timeline(t)
	if final.StepsText == "" || final.StepsText != strings.TrimSpace(final.StepsText) {
		t.Fatalf("stepsText = %q", final.StepsText)
	}
	f.app.Contract(t, tlScenario, "TaskTimeline", final, tlMask)
}

// TestSubsteps is the substep scenario of a step agent and its orchestrator. Contract
// ade-timeline keys Substeps#*.
func TestSubsteps(t *testing.T) {
	f := newTLFixture(t)
	b := f.app.W.AdeBoard
	var replies, invalid []string
	reply := func(text string, err error) string {
		t.Helper()
		text = f.mustText(t, text, err)
		replies = append(replies, text)
		return text
	}
	refused := func(what string, want []string, err error) {
		t.Helper()
		if err == nil {
			t.Fatalf("%s: accepted, want a refusal", what)
		}
		for _, w := range want {
			if !strings.Contains(err.Error(), w) {
				t.Fatalf("%s: %q lacks %q", what, err, w)
			}
		}
		invalid = append(invalid, err.Error())
	}
	sub := func(names ...string) *[]agentmcp.StepEntry {
		out := make([]agentmcp.StepEntry, len(names))
		for i, n := range names {
			out[i] = agentmcp.StepEntry{Name: n}
		}
		return &out
	}

	reply(b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Plan"}, {Name: "Build", Steps: sub("unit tests", "e2e", "lint")}, {Name: "Review"}}))
	// A step agent before any step is entered has no step to hold substeps.
	_, err := b.SetSteps(ctx, f.step, []agentmcp.StepEntry{{Name: "x"}})
	refused("no own step", []string{"own no step", "message.send"}, err)

	reply(b.EnterStep(ctx, f.orch, "Build"))
	got := reply(b.SetSteps(ctx, f.step, []agentmcp.StepEntry{
		{Name: "unit tests", State: "done"}, {Name: "e2e", State: "partial"}, {Name: "lint"}, {Name: "docs"},
	}))
	if want := "[>] 2 Build  (1/4)\n    [x] 1 unit tests\n    [~] 2 e2e\n    [ ] 3 lint\n    [+] 4 docs"; !strings.Contains(got, want) || !strings.HasSuffix(got, "Substeps: 1/4") {
		t.Fatalf("substeps reply = %q, want %q and a total", got, want)
	}

	// The list rule: a list lacks an entry the list had.
	_, err = b.SetSteps(ctx, f.step, []agentmcp.StepEntry{{Name: "unit tests"}, {Name: "e2e"}, {Name: "docs"}})
	refused("omitted substep", []string{"substeps list of Build lacks lint", "state skipped and a reason"}, err)
	_, err = b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Plan"}, {Name: "Review"}})
	refused("omitted step", []string{"steps list lacks Build"}, err)
	_, err = b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Plan"}, {Name: "Build", Steps: sub("unit tests")}, {Name: "Review"}})
	refused("omitted substep through the orchestrator", []string{"substeps list of Build lacks e2e"}, err)

	reply(b.SetSteps(ctx, f.step, []agentmcp.StepEntry{
		{Name: "unit tests"}, {Name: "e2e"}, {Name: "lint", State: "skipped", Reason: "no linter in this repo"}, {Name: "docs"},
	}))
	// The orchestrator reorders its list without substeps: Build keeps its own.
	reply(b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Build"}, {Name: "Plan"}, {Name: "Review"}}))
	if s := stepRow(t, f.timeline(t), "Build"); len(s.Steps) != 4 || s.Closed != 2 {
		t.Fatalf("Build after a reorder = %+v, want its 4 substeps, 2 closed", s)
	}

	// A finish never waits for substeps; unticked ones close with it, partial stays.
	reply(b.FinishStep(ctx, f.step, agentmcp.FinishStepArgs{Outcome: "done"}))
	s := stepRow(t, f.timeline(t), "Build")
	if s.Mark != adewire.MarkDone || s.Steps[1].Mark != adewire.MarkPartial || s.Steps[0].Mark != adewire.MarkDone || s.Steps[3].Mark != adewire.MarkDone || s.Closed != 3 {
		t.Fatalf("Build = %+v, want done, unticked substeps done, e2e still partial, 3 closed", s)
	}

	// A drop is a skip with a reason, and stays visible.
	reply(b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Build"}, {Name: "Plan"}, {Name: "Review", State: "skipped", Reason: "covered by the e2e run"}}))
	final := f.timeline(t)
	if s := stepRow(t, final, "Review"); s.Mark != adewire.MarkSkipped || s.Reason != "covered by the e2e run" {
		t.Fatalf("Review = %+v, want skipped with its reason", s)
	}
	if final.Total != 4 || final.Closed != 3 || !strings.HasSuffix(final.StepsText, "Substeps: 3/4") {
		t.Fatalf("totals = %d/%d in %q, want 3/4", final.Closed, final.Total, final.StepsText)
	}
	for i, r := range replies {
		f.app.Contract(t, tlScenario, "Substeps#reply["+strconv.Itoa(i)+"]", r)
	}
	for i, r := range invalid {
		f.app.Contract(t, tlScenario, "Substeps#invalid["+strconv.Itoa(i)+"]", r)
	}
	f.app.Contract(t, tlScenario, "Substeps#timeline", final, tlMask)
}
