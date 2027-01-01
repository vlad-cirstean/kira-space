package claude

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	coremodel "github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// stopGateOn turns on the owner's stop setting; off, Kira only records a reminder.
func stopGateOn(t *testing.T, f *adeFixture) {
	t.Helper()
	on := true
	if _, err := f.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Agent: &model.AgentPatch{StopGate: &on}}}); err != nil {
		t.Fatalf("Settings.Set stopGate: %v", err)
	}
}

// TestAdeStopGate stops a spawned step agent with its step open: Kira answers the Stop with the
// gate, the agent finishes the step, and the orchestrator receives one forwarded message with the
// finish.
func TestAdeStopGate(t *testing.T) {
	f := newAdeFixture(t, allowDraft)
	stopGateOn(t, f)
	task := f.createTask(t, "Real stop gate")
	orch, orchMark := f.openOrchestrator(t, task, "feat/real-stop-gate")
	o := f.installOpener(t, orch.Cwd)
	// An orchestrator that has not yet ended a turn is not idle, so give it one.
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: orch.SessionID, Message: "Reply with the single word ready."}); err != nil {
		t.Fatalf("Send to the orchestrator: %v", err)
	}
	f.waitTurns(t, orchMark, orch.TerminalID, 1)
	f.enterWorkStep(t, task.ID)

	// The spawned agent is told only to reply; the gate is what makes it finish the step.
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: orch.SessionID, Message: "Call the state tool once: action agent.spawn, " +
		"args {name: work, worktree: " + orch.Cwd + ", prompt: \"Reply with the single word hi.\", model: " + claudeModel + ", effort: low}. Then reply done."}); err != nil {
		t.Fatalf("Send spawn: %v", err)
	}
	var term string
	f.waitScreen(t, 3*time.Minute, orchMark, orch.TerminalID, "agent.spawn opening a terminal", func() bool { term = o.get(0); return term != "" })
	var child adewire.Session
	testx.WaitUntil(t, time.Minute, func() bool {
		res, err := f.W.AdeTask.Sessions(ctx)
		if err != nil {
			return false
		}
		for _, s := range res.Sessions {
			if s.TerminalID == term {
				child = s
			}
		}
		return child.ID != ""
	})
	finished := func() bool {
		for _, e := range f.timelineOf(t, task.ID).Events {
			if e.Kind == adewire.EventStepFinish && e.Actor.SessionID == child.ID {
				return true
			}
		}
		return false
	}
	for deadline := time.Now().Add(3 * time.Minute); !finished(); time.Sleep(2 * time.Second) {
		if time.Now().After(deadline) {
			t.Fatalf("the step was never finished; timeline %+v\nhook events %+v\nscreen:\n%s", f.timelineOf(t, task.ID).Events, f.agentEvents(t, 0, term), f.screenTail(t, 0, term, 2500))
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
			t.Fatalf("no finish was forwarded; timeline %+v\nhook events %+v", f.timelineOf(t, task.ID).Events, f.agentEvents(t, 0, term))
		}
	}
	if got := forwarded(); len(got) != 1 || !strings.Contains(got[0].Text, "Step Work finished") {
		t.Fatalf("forwarded = %+v, want one finish of Work", got)
	}
	f.requireCostUnder(t)
}

// TestAdeSyncReminder stops the orchestrator after a step finish was forwarded to it, undecided:
// Kira answers the Stop with the sync reminder and the orchestrator decides the step.
func TestAdeSyncReminder(t *testing.T) {
	f := newAdeFixture(t, allowDraft)
	stopGateOn(t, f)
	task := f.createTask(t, "Real sync reminder")
	orch, orchMark := f.openOrchestrator(t, task, "feat/real-sync-reminder")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: orch.SessionID, Message: "Reply with the single word ready."}); err != nil {
		t.Fatalf("Send to the orchestrator: %v", err)
	}
	f.waitTurns(t, orchMark, orch.TerminalID, 1)
	f.enterWorkStep(t, task.ID)
	const stepSession = "sync-step"
	f.insertSession(t, coremodel.AdeSession{ID: stepSession, Mode: coremodel.AdeSessionModeTUI, State: coremodel.AdeSessionStateRunning, TaskID: task.ID, Name: "work", Cwd: orch.Cwd})
	step := f.agentTools(t, testseam.AgentGrantArgs{TaskID: task.ID, StepID: "work", SessionID: stepSession, Role: agentmcp.RoleStep})
	callState(t, step, "step.finish", map[string]any{"status": "done"})
	if _, err := f.Test.StopCheck(ctx, testseam.SessionArgs{SessionID: stepSession}); err != nil {
		t.Fatalf("StopCheck: %v", err)
	}
	decided := func() bool {
		for _, e := range f.timelineOf(t, task.ID).Events {
			if e.Decision != "" && e.Actor.SessionID == orch.SessionID {
				return true
			}
		}
		return false
	}
	for deadline := time.Now().Add(3 * time.Minute); !decided(); time.Sleep(2 * time.Second) {
		if time.Now().After(deadline) {
			t.Fatalf("the orchestrator never decided the step; timeline %+v\nhook events %+v\nscreen:\n%s", f.timelineOf(t, task.ID).Events, f.agentEvents(t, 0, orch.TerminalID), f.screenTail(t, 0, orch.TerminalID, 2500))
		}
	}
	f.requireCostUnder(t)
}

// enterWorkStep gives the task one step and enters it, as its orchestrator would.
func (f *adeFixture) enterWorkStep(t *testing.T, taskID string) {
	t.Helper()
	orch := f.agentTools(t, testseam.AgentGrantArgs{TaskID: taskID, Role: agentmcp.RoleOrchestrator})
	callState(t, orch, "steps.set", map[string]any{"steps": []agentmcp.StepEntry{{Name: "Work"}}})
	callState(t, orch, "step.enter", map[string]any{"name": "Work"})
}

// insertSession records a session no process backs, on the running backend's database.
func (f *adeFixture) insertSession(t *testing.T, rec coremodel.AdeSession) {
	t.Helper()
	db, err := sqlitex.Open(filepath.Join(f.SpaceHome, "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	if err := (&repos.AdeSessionsRepo{DB: db, Dialect: sqlb.Dialect{}}).InsertTUI(rec); err != nil {
		t.Fatalf("InsertTUI: %v", err)
	}
}
