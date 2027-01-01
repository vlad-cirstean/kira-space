package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// stop gate and finish forwarding. Contract ade-stop-gate: tests/claude TestAdeStopGate reads the
// same texts.

const gateScenario = "ade-stop-gate"

// stopGateFixture is a task with open TUI sessions for its orchestrator and a "Ship" step agent.
// The orchestrator is in a turn, so its mail queues until deliver ends it.
func stopGateFixture(t *testing.T) (f *tlFixture, orchID, stepID string) {
	t.Helper()
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	sup := newSupFixture(t, []fakeagent.Action{{WaitFile: hold}})
	orch := sup.start(t)
	f = sup.tlFixture
	f.worktree = branchOf(t, board(t, f.app), f.task.ID, sup.repoID).Worktree
	prompted(t, f.app, orch.TerminalID)
	ship := spawnNamed(t, f, "ship")
	f.step = agentmcp.SpaceCall{TaskID: f.task.ID, StepID: "ship", SessionID: ship, Role: agentmcp.RoleStep}
	return f, orch.SessionID, ship
}

// spawnNamed starts a named agent on the task's worktree, in a turn, and returns its session id.
func spawnNamed(t *testing.T, f *tlFixture, name string) string {
	t.Helper()
	if _, err := tools(t, f.app).LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: name, Worktree: f.worktree}); err != nil {
		t.Fatal(err)
	}
	res, err := f.app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range res.Sessions {
		if s.Name == name {
			waitSession(t, f.app, s.ID, "running")
			prompted(t, f.app, s.TerminalID)
			return s.ID
		}
	}
	t.Fatalf("no session %s in %+v", name, res.Sessions)
	return ""
}

// deliver ends the session's turn and confirms the paste of its queued mail.
func deliver(t *testing.T, app *wireapp.App, sessionID string, seen map[string]bool) {
	t.Helper()
	terminalID := sessionByID(t, app, sessionID).TerminalID
	turnEnd(t, app, terminalID)
	prompted(t, app, terminalID, waitRefs(t, app, seen))
}

// stepEvents is the timeline without the events the sessions' launches add.
func stepEvents(tl adewire.TaskTimeline) adewire.TaskTimeline {
	tl.Events = slices.DeleteFunc(tl.Events, func(e adewire.TimelineEvent) bool {
		return e.Kind == adewire.EventSpawn || e.Kind == adewire.EventSessionStart && e.Actor.Role == model.AdeActorKira
	})
	return tl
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
	b := tools(t, f.app)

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
	for _, want := range []string{"Ship", "Login form works", "wire form", "validate", "handovers/draft-Ship.md", "state step.finish"} {
		if !strings.Contains(gate, want) {
			t.Fatalf("gate = %q, want it to contain %q", gate, want)
		}
	}
	f.app.Contract(t, gateScenario, "Gate#open", gate)
	if got := b.OnStop(orch); got != "" {
		t.Fatalf("orchestrator stop = %q, want none: a current step needs no reminder", got)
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

func TestSyncReminder(t *testing.T) {
	f, orch, step := stopGateFixture(t)
	b := tools(t, f.app)

	if got := b.OnStop(orch); got != "" {
		t.Fatalf("no steps: %q, want none", got)
	}
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship"}, {Name: "review"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}
	if got := b.OnStop(orch); got != "" {
		t.Fatalf("a current step with no undecided finish: %q, want none", got)
	}

	// The forward is queued until the mailbox pastes it, so the orchestrator is not told yet.
	if _, err := b.FinishStep(ctx, f.step, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	b.OnStop(step)
	if got := b.OnStop(orch); got != "" {
		t.Fatalf("queued forward: %q, want none", got)
	}
	fwd := finishMessages(t, f)
	if len(fwd) != 1 {
		t.Fatalf("forwarded = %+v", fwd)
	}
	seen := map[string]bool{}
	deliver(t, f.app, orch, seen)
	waitMail(t, f, fwd[0].Text, adewire.MailDelivered)
	got := b.OnStop(orch)
	if !strings.Contains(got, "Step Ship finished: state step.decide.") {
		t.Fatalf("decide reminder = %q", got)
	}
	f.app.Contract(t, gateScenario, "Sync#decide", got)

	// A second delivered finish of the step: one decision answers it, the older one never counts.
	if _, err := b.FinishStep(ctx, f.step, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	b.OnStop(step)
	fwd = finishMessages(t, f)
	if len(fwd) != 2 {
		t.Fatalf("forwarded after second finish = %+v", fwd)
	}
	deliver(t, f.app, orch, seen)
	testx.WaitUntil(t, waitFor, func() bool { return finishMessages(t, f)[1].MailState == adewire.MailDelivered })
	if got := b.OnStop(orch); !strings.Contains(got, "Step Ship finished: state step.decide.") {
		t.Fatalf("second finish reminder = %q", got)
	}

	// A third finish never forwarded (its session stops no more): the decision binds to it, and
	// still answers the older forwarded finish.
	if _, err := b.FinishStep(ctx, f.step, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.DecideStep(ctx, f.orch, "Ship", adewire.DecisionAccept, "ok"); err != nil {
		t.Fatal(err)
	}
	if got := b.OnStop(orch); got != "" {
		t.Fatalf("after decision: %q, want none", got)
	}

	// A done task is never reminded.
	if _, err := b.FinishStep(ctx, f.step, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	b.OnStop(step)
	fwd = finishMessages(t, f)
	deliver(t, f.app, orch, seen)
	testx.WaitUntil(t, waitFor, func() bool { return finishMessages(t, f)[len(fwd)-1].MailState == adewire.MailDelivered })
	if got := b.OnStop(orch); got == "" {
		t.Fatal("an undecided finish: want a reminder")
	}
	done := true
	if _, err := f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.task.ID, Patch: adewire.TaskPatch{Done: &done}}); err != nil {
		t.Fatal(err)
	}
	if got := b.OnStop(orch); got != "" {
		t.Fatalf("done task: %q, want none", got)
	}
}

// A spawned helper whose name spells no rail step owns none: no gate, no finish, no substeps.
func TestStopGateHelperOwnsNoStep(t *testing.T) {
	f, _, _ := stopGateFixture(t)
	b := tools(t, f.app)
	explorer := spawnNamed(t, f, "explorer")
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship", Goal: "Login form works"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}
	helper := agentmcp.SpaceCall{TaskID: f.task.ID, SessionID: explorer, Role: agentmcp.RoleStep}
	if got := b.OnStop(explorer); got != "" {
		t.Fatalf("helper gated: %q", got)
	}
	if _, err := b.FinishStep(ctx, helper, agentmcp.FinishStepArgs{Outcome: "done"}); err == nil || !strings.Contains(err.Error(), "own no step") {
		t.Fatalf("helper finish err = %v, want own no step", err)
	}
	if _, err := b.SetSteps(ctx, helper, []agentmcp.StepEntry{{Name: "x"}}); err == nil || !strings.Contains(err.Error(), "own no step") {
		t.Fatalf("helper steps err = %v, want own no step", err)
	}
	if n := len(finishMessages(t, f)); n != 0 {
		t.Fatalf("%d finish messages from a helper", n)
	}
}

// A named step agent finishes only its own step, not the one the orchestrator has entered.
func TestStopGateNamedAgentFinishesOnlyOwnStep(t *testing.T) {
	f, _, ship := stopGateFixture(t)
	b := tools(t, f.app)
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship", Goal: "Login form works"}, {Name: "Review", Goal: "Reviewed"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Review"); err != nil {
		t.Fatal(err)
	}
	named := agentmcp.SpaceCall{TaskID: f.task.ID, SessionID: ship, Role: agentmcp.RoleStep}
	if _, err := b.FinishStep(ctx, named, agentmcp.FinishStepArgs{Name: "Review", Outcome: "done"}); err == nil || !strings.Contains(err.Error(), "your own step (Ship)") {
		t.Fatalf("finish of the orchestrator's step err = %v, want own step Ship", err)
	}
}

const shipBook = "# Ship book\n\nHow shipping goes.\n\n## Ship\n\nShip the login form.\n\nDone when: the form submits.\n\n## Review\n\nReview it.\n"

func (f *tlFixture) pickPlaybook(t *testing.T, text string) {
	t.Helper()
	svc := f.app.W.AdeTask
	entry, err := svc.NewPlaybook(ctx, adewire.NewPlaybookArgs{Name: "Ship book"})
	if err != nil {
		t.Fatalf("NewPlaybook: %v", err)
	}
	if _, err := svc.SavePlaybook(ctx, adewire.SavePlaybookArgs{FileName: entry.FileName, Text: text}); err != nil {
		t.Fatalf("SavePlaybook: %v", err)
	}
	if err := tools(t, f.app).PickWorkflow(ctx, f.orch, "ship-book", "fits"); err != nil {
		t.Fatalf("PickWorkflow: %v", err)
	}
}

func lastEvent(t *testing.T, f *tlFixture, kind string) adewire.TimelineEvent {
	t.Helper()
	evs := f.timeline(t).Events
	for i := len(evs) - 1; i >= 0; i-- {
		if evs[i].Kind == kind {
			return evs[i]
		}
	}
	t.Fatalf("no %s event in %+v", kind, evs)
	return adewire.TimelineEvent{}
}

func TestStepDecisions(t *testing.T) {
	f, _, step := stopGateFixture(t)
	b := tools(t, f.app)
	f.pickPlaybook(t, shipBook)
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship"}, {Name: "Extra"}, {Name: "Docs"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}
	gate := b.OnStop(step)
	for _, want := range []string{"Phase: Ship the login form.", "Done when: the form submits."} {
		if !strings.Contains(gate, want) {
			t.Fatalf("gate = %q, want %q", gate, want)
		}
	}
	tl := f.timeline(t)
	if tl.Playbook != "ship-book" || !tl.PlaybookFound {
		t.Fatalf("playbook = %q found %v", tl.Playbook, tl.PlaybookFound)
	}
	if stepRow(t, tl, "Ship").OffPlaybook || !stepRow(t, tl, "Extra").OffPlaybook {
		t.Fatalf("off-playbook marks = %+v", tl.Steps)
	}

	// Accept closes the step as done and answers the finish that was forwarded.
	if _, err := b.FinishStep(ctx, f.step, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	b.OnStop(step)
	fwd := finishMessages(t, f)
	if len(fwd) != 1 {
		t.Fatalf("forwarded = %+v", fwd)
	}
	if _, err := b.DecideStep(ctx, f.orch, "Ship", adewire.DecisionAccept, "matches the goal"); err != nil {
		t.Fatal(err)
	}
	if ev := lastEvent(t, f, adewire.EventStepFinish); ev.Decision != adewire.DecisionAccept || ev.FinishOf != fwd[0].FinishOf || ev.Actor.Role != "orchestrator" {
		t.Fatalf("accept event = %+v, want it to answer finish %s", ev, fwd[0].FinishOf)
	}
	if s := stepRow(t, f.timeline(t), "Ship"); s.Mark != adewire.MarkDone {
		t.Fatalf("Ship = %+v, want done", s)
	}

	// Divergence closes an off-playbook step as done and keeps its reason.
	if _, err := b.DecideStep(ctx, f.orch, "Extra", adewire.DecisionDivergence, "the user asked for it"); err != nil {
		t.Fatal(err)
	}
	if s := stepRow(t, f.timeline(t), "Extra"); s.Mark != adewire.MarkDone || s.Divergence != "the user asked for it" {
		t.Fatalf("Extra = %+v, want done with its divergence", s)
	}
	if ev := lastEvent(t, f, adewire.EventDivergence); ev.Step != "Extra" || ev.Decision != adewire.DecisionDivergence {
		t.Fatalf("divergence event = %+v", ev)
	}

	if _, err := b.DecideStep(ctx, f.orch, "Docs", adewire.DecisionSkip, "no docs change"); err != nil {
		t.Fatal(err)
	}
	if s := stepRow(t, f.timeline(t), "Docs"); s.Mark != adewire.MarkSkipped {
		t.Fatalf("Docs = %+v, want skipped", s)
	}

	// Send back: the step is current again, its session is told, and its next stop is gated. A
	// step TUI session reports with the orchestrator's grant.
	asOrch := f.step
	asOrch.Role = agentmcp.RoleOrchestrator
	if _, err := b.FinishStep(ctx, asOrch, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.DecideStep(ctx, f.orch, "Ship", adewire.DecisionSendBack, "validation missing"); err != nil {
		t.Fatal(err)
	}
	tl = f.timeline(t)
	if tl.Current != "Ship" || stepRow(t, tl, "Ship").Mark != adewire.MarkCurrent {
		t.Fatalf("after sendBack current = %q", tl.Current)
	}
	var told *adewire.TimelineEvent
	for _, e := range messageEvents(t, f) {
		if e.Actor.Role == "orchestrator" {
			told = &e
		}
	}
	if told == nil || !strings.Contains(told.Text, "validation missing") || told.To != "ship" {
		t.Fatalf("sendBack message = %+v, want one to ship with the reason", told)
	}
	if got := b.OnStop(step); !strings.Contains(got, "still open") {
		t.Fatalf("stop after sendBack = %q, want the gate", got)
	}
	f.app.Contract(t, gateScenario, "Message#sentBack", told.Text)
	f.app.Contract(t, tlScenario, "Divergence#timeline", stepEvents(f.timeline(t)), tlMask)
}

const reminderScenario = "ade-stop-reminder"

func stopReminders(t *testing.T, f *tlFixture) []adewire.TimelineEvent {
	t.Helper()
	var out []adewire.TimelineEvent
	for _, e := range f.timeline(t).Events {
		if e.Kind == adewire.EventStopReminder {
			out = append(out, e)
		}
	}
	return out
}

// With the stop gate off the stop passes and the timeline carries one reminder; on, the stop gets
// the gate text once and the next stop passes.
func TestStopGateSetting(t *testing.T) {
	f, _, step := stopGateFixture(t)
	b := tools(t, f.app)
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship", Goal: "Login form works"}, {Name: "review"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}

	if got := b.StopAnswer(step); got != "" {
		t.Fatalf("StopAnswer with the gate off = %q, want none", got)
	}
	b.StopAnswer(step)
	rems := stopReminders(t, f)
	if len(rems) != 1 || rems[0].Reminder != adewire.ReminderStep || rems[0].Step != "Ship" || rems[0].Actor.Role != model.AdeActorKira {
		t.Fatalf("reminders = %+v, want one step reminder for Ship by kira", rems)
	}
	f.app.Contract(t, reminderScenario, "Event#reminder", rems[0], tlMask)

	// After a write by the orchestrator, the next stop writes a new reminder.
	if err := b.SetStatus(ctx, f.orch, "CI on api", ""); err != nil {
		t.Fatal(err)
	}
	b.StopAnswer(step)
	if n := len(stopReminders(t, f)); n != 2 {
		t.Fatalf("%d reminders after a new stop, want 2", n)
	}

	setAgentRules(t, f.app, model.AgentPatch{StopGate: ptr(true)})
	gate := b.StopAnswer(step)
	if !strings.Contains(gate, "Login form works") {
		t.Fatalf("StopAnswer with the gate on = %q, want the gate text", gate)
	}
	if n := len(stopReminders(t, f)); n != 2 {
		t.Fatalf("%d reminders with the gate on, want no new one", n)
	}
}
