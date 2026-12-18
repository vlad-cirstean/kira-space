package adeflow_test

import (
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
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
		{ID: "step-1", Mode: model.AdeSessionModeTUI, State: model.AdeSessionStateRunning, TaskID: f.task.ID, Name: "ship", Cwd: f.app.Work},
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
	for _, want := range []string{"Ship", "Login form works", "wire form", "validate", "handovers/draft-Ship.md", "state step.finish"} {
		if !strings.Contains(gate, want) {
			t.Fatalf("gate = %q, want it to contain %q", gate, want)
		}
	}
	f.app.Contract(t, gateScenario, "Gate#open", gate)
	if got := b.OnStop(orch); !strings.Contains(got, "No status since step Ship began") {
		t.Fatalf("orchestrator stop = %q, want the status reminder", got)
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
	b := f.app.W.AdeBoard

	if got := b.OnStop(orch); got != "" {
		t.Fatalf("no steps: %q, want none", got)
	}
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship"}, {Name: "review"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}
	got := b.OnStop(orch)
	if !strings.Contains(got, "No status since step Ship began: state status.set.") || strings.Contains(got, "step.decide") {
		t.Fatalf("status reminder = %q", got)
	}
	f.app.Contract(t, gateScenario, "Sync#status", got)

	if _, err := b.SetStatus(ctx, f.orch, "building", "", ""); err != nil {
		t.Fatal(err)
	}
	if got := b.OnStop(orch); got != "" {
		t.Fatalf("after status.set: %q, want none", got)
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
	if err := f.app.W.Repos.AdeTasks.MarkDelivered([]string{fwd[0].ID}, time.Now().UnixMilli()); err != nil {
		t.Fatal(err)
	}
	got = b.OnStop(orch)
	if !strings.Contains(got, "Step Ship finished: state step.decide.") || strings.Contains(got, "status.set") {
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
	if err := f.app.W.Repos.AdeTasks.MarkDelivered([]string{fwd[1].ID}, time.Now().UnixMilli()); err != nil {
		t.Fatal(err)
	}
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
	if _, err := b.EnterStep(ctx, f.orch, "review"); err != nil {
		t.Fatal(err)
	}
	if got := b.OnStop(orch); got == "" {
		t.Fatal("stale status on review: want a reminder")
	}
	if _, err := f.app.W.Repos.AdeTasks.SetDone(f.task.ID, true); err != nil {
		t.Fatal(err)
	}
	if got := b.OnStop(orch); got != "" {
		t.Fatalf("done task: %q, want none", got)
	}
}

// A spawned helper whose name spells no rail step owns none: no gate, no finish, no substeps.
func TestStopGateHelperOwnsNoStep(t *testing.T) {
	f, _, _ := stopGateFixture(t)
	b := f.app.W.AdeBoard
	if err := f.app.W.Repos.AdeSessions.InsertTUI(model.AdeSession{ID: "helper-1", Mode: model.AdeSessionModeTUI, State: model.AdeSessionStateRunning, TaskID: f.task.ID, Name: "explorer", Cwd: f.app.Work}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship", Goal: "Login form works"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}
	helper := agentmcp.SpaceCall{TaskID: f.task.ID, SessionID: "helper-1", Role: agentmcp.RoleStep}
	if got := b.OnStop("helper-1"); got != "" {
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
	f, _, _ := stopGateFixture(t)
	b := f.app.W.AdeBoard
	if err := f.app.W.Repos.AdeSessions.InsertTUI(model.AdeSession{ID: "ship-1", Mode: model.AdeSessionModeTUI, State: model.AdeSessionStateRunning, TaskID: f.task.ID, Name: "ship", Cwd: f.app.Work}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship", Goal: "Login form works"}, {Name: "Review", Goal: "Reviewed"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Review"); err != nil {
		t.Fatal(err)
	}
	named := agentmcp.SpaceCall{TaskID: f.task.ID, SessionID: "ship-1", Role: agentmcp.RoleStep}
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
	if err := f.app.W.AdeBoard.PickWorkflow(ctx, f.orch, "ship-book", "fits"); err != nil {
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
	b := f.app.W.AdeBoard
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
	f.app.Contract(t, tlScenario, "Divergence#timeline", f.timeline(t), tlMask)
}

const reminderScenario = "ade-stop-reminder"

func setAgentRules(t *testing.T, app *flowharness.App, p model.AgentPatch) {
	t.Helper()
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Agent: &p}}); err != nil {
		t.Fatalf("Settings.Set: %v", err)
	}
}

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

// With the stop gate off the stop passes and the board carries one reminder; on, the stop gets the
// gate text once and the next stop passes.
func TestStopGateSetting(t *testing.T) {
	f, _, step := stopGateFixture(t)
	b := f.app.W.AdeBoard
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
	task := taskByID(t, f.app, f.task.ID)
	if task.Reminder == nil || task.Reminder.Kind != adewire.ReminderStep || task.Reminder.Step != "Ship" {
		t.Fatalf("task reminder = %+v, want the Ship step reminder", task.Reminder)
	}
	f.app.Contract(t, reminderScenario, "Task#reminder", task.Reminder, tlMask)
	f.app.Contract(t, reminderScenario, "Event#reminder", rems[0], tlMask)

	// A write by the orchestrator ends the standing reminder; the next stop writes a new one.
	if _, err := b.SetStatus(ctx, f.orch, "building", "", ""); err != nil {
		t.Fatal(err)
	}
	if taskByID(t, f.app, f.task.ID).Reminder != nil {
		t.Fatal("reminder still stands after the orchestrator wrote")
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

func ptr[T any](v T) *T { return &v }
