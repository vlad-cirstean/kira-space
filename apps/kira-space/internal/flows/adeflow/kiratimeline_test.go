package adeflow_test

import (
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Kira-observed timeline events. Contract ade-kira-timeline: tests/ui/ade-v2-timeline.spec.ts and
// tests/mobile/timeline.spec.ts read it.

const (
	tuRepoKey = "forge|forge.test|acme/api"
	itBranch  = "feat/KIRA-12-login"
	itPR7     = "https://forge.test/acme/api/-/merge_requests/7"
)

func refresh(t *testing.T, app *flowharness.App) {
	t.Helper()
	if _, err := app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{}); err != nil {
		t.Fatalf("Refresh: %v", err)
	}
	app.W.AdeBoard.WaitRefreshTails() // the change request watch runs after Refresh returns
}

var ktMask = flowharness.Mask("id", "taskId", "at", "sessionId", "branchId", "startedAt", "lastActiveAt", "terminalId", "cwd", "agentSessionId",
	"deliveredAt", "sentAt")

// kiraEvents is the task's timeline events written by Kira, oldest first, once one of kind last
// landed: the fact queue writes in order, so everything queued before it landed too.
func kiraEvents(t *testing.T, app *flowharness.App, taskID, last string) []adewire.TimelineEvent {
	t.Helper()
	var out []adewire.TimelineEvent
	testx.WaitUntil(t, waitFor, func() bool {
		out = kiraEventsNow(t, app, taskID)
		return slices.ContainsFunc(out, func(e adewire.TimelineEvent) bool { return e.Kind == last })
	})
	return out
}

func kiraEventsNow(t *testing.T, app *flowharness.App, taskID string) []adewire.TimelineEvent {
	t.Helper()
	tl, err := app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatalf("Timeline: %v", err)
	}
	var out []adewire.TimelineEvent
	for _, e := range tl.Events {
		if e.Actor.Role == model.AdeActorKira && e.Kind != adewire.EventPush {
			out = append(out, e)
		}
	}
	return out
}

func kinds(evs []adewire.TimelineEvent) []string {
	out := make([]string, len(evs))
	for i, e := range evs {
		out[i] = e.Kind
	}
	return out
}

func TestKiraTimeline(t *testing.T) {
	forge := fakehost.New()
	f := newTaskFixture(t, []fakeagent.Action{{Name: "sleep"}},
		flowharness.WithGitHost(forge), flowharness.WithoutGh(), flowharness.WithTrackerGrace(time.Second))
	app := f.app
	gitOut(t, f.repo.Dir, "remote", "set-url", "origin", "https://forge.test/acme/api.git")
	store := app.W.Repos.GitHostChangeRequests
	if err := store.PutSyncState(tuRepoKey, model.GitHostSyncState{BackfillComplete: true, SchemaVersion: model.GitHostSchemaVersion}); err != nil {
		t.Fatal(err)
	}
	row := model.GitHostChangeRequest{
		Number: 7, HeadRef: itBranch, HeadOwner: "acme", BaseRef: "main", State: "open", Title: "Fix login",
		URL: itPR7, UpdatedAt: 1, HeadSha: "a1",
	}
	putCR := func(edit func(*model.GitHostChangeRequest)) {
		t.Helper()
		edit(&row)
		row.UpdatedAt++
		if _, err := store.UpsertChangeRequests(tuRepoKey, []model.GitHostChangeRequest{row}); err != nil {
			t.Fatal(err)
		}
		refresh(t, app)
	}

	l := f.start(t, itBranch)
	waitSession(t, app, l.SessionID, "running")
	tr := app.W.Tracker
	hook := func(ev harness.AgentEvent) {
		ev.TerminalID = l.TerminalID
		tr.HandleEvent(ev)
	}
	// The branch has no change request yet: the first observation is the baseline.
	refresh(t, app)

	hook(harness.AgentEvent{Event: harness.EventPrompt})
	hook(harness.AgentEvent{Event: harness.EventToolStart, ToolName: "Bash", ToolUseID: "u1"})
	hook(harness.AgentEvent{Event: harness.EventToolEnd, ToolName: "Bash", ToolUseID: "u1"})
	hook(harness.AgentEvent{Event: harness.EventNotification, NeedsInput: true})
	hook(harness.AgentEvent{Event: harness.EventNotification, NeedsInput: true})
	compact := harness.AgentEvent{TerminalID: l.TerminalID, Event: harness.EventSessionStart, Source: "compact"}
	tr.Answer(compact)
	tr.HandleEvent(compact)
	hook(harness.AgentEvent{Event: harness.EventPrompt})
	hook(harness.AgentEvent{Event: harness.EventTurnEnd})
	hook(harness.AgentEvent{Event: harness.EventPrompt})
	hook(harness.AgentEvent{Event: harness.EventTurnEnd}) // within the gap: dropped

	putCR(func(*model.GitHostChangeRequest) {})
	putCR(func(r *model.GitHostChangeRequest) { r.ChecksState = "FAILURE" })
	putCR(func(r *model.GitHostChangeRequest) { r.HeadSha = "a2" }) // a new head failing again
	putCR(func(r *model.GitHostChangeRequest) { r.ChecksState = "SUCCESS" })
	putCR(func(r *model.GitHostChangeRequest) { r.ReviewDecision = "CHANGES_REQUESTED" })
	putCR(func(r *model.GitHostChangeRequest) { r.ReviewDecision = "APPROVED" })
	putCR(func(r *model.GitHostChangeRequest) { r.State = "closed" })
	putCR(func(r *model.GitHostChangeRequest) { r.State = "open" }) // reopening records nothing
	putCR(func(r *model.GitHostChangeRequest) { r.State = "merged" })

	if err := app.W.AdeTask.CloseSession(ctx, adewire.CloseSessionArgs{SessionID: l.SessionID}); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, l.SessionID, "stopped")

	// Kira's notices to the running agent are TestRepoWake's.
	evs := slices.DeleteFunc(kiraEvents(t, app, f.taskID, adewire.EventSessionEnd),
		func(e adewire.TimelineEvent) bool { return e.Kind == adewire.EventMessage })
	want := []string{
		"session.start", "session.input", "session.compact", "session.finished",
		"pr.open", "ci.change", "ci.change", "ci.change", "pr.change", "pr.change", "pr.change", "pr.merge", "session.end",
	}
	if got := kinds(evs); len(got) != len(want) {
		t.Fatalf("kira events = %v, want %v", got, want)
	} else {
		for i := range want {
			if got[i] != want[i] {
				t.Fatalf("kira events = %v, want %v", got, want)
			}
		}
	}
	if fin := evs[3]; fin.Tool != "Bash" {
		t.Fatalf("finished = %+v, want last tool Bash", fin)
	}
	if end := evs[12]; end.Ended != adewire.SessionClosed || end.Tool != "Bash" {
		t.Fatalf("end = %+v, want closed after Bash", end)
	}
	if a, b, c := evs[5], evs[6], evs[7]; a.Status != adewire.CIFailed || b.Status != adewire.CIFailed || c.Status != adewire.CIPassed {
		t.Fatalf("ci events = %+v %+v %+v, want failed, failed, passed", a, b, c)
	}

	for i, status := range []string{adewire.PRChangesRequested, adewire.PRApproved, adewire.PRClosed} {
		if got := evs[8+i].Status; got != status {
			t.Fatalf("pr.change %d status = %q, want %q", i, got, status)
		}
	}

	// The tracker forgot the session: the store holds its last tool.
	sess := waitSession(t, app, l.SessionID, "stopped")
	if sess.LastTool != "Bash" {
		t.Fatalf("session last tool = %q, want Bash", sess.LastTool)
	}
	tl, err := app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: f.taskID})
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, "ade-kira-timeline", "KiraTimeline#timeline", tl, ktMask)
	sessions, err := app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, "ade-kira-timeline", "KiraTimeline#sessions", sessions, ktMask)
}

func TestKiraTimelineGateReminder(t *testing.T) {
	f, _, step := stopGateFixture(t)
	b := f.app.W.AdeBoard
	if _, err := b.SetSteps(ctx, f.orch, []agentmcp.StepEntry{{Name: "Ship", Goal: "Login form works"}, {Name: "review"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := b.EnterStep(ctx, f.orch, "Ship"); err != nil {
		t.Fatal(err)
	}
	setAgentRules(t, f.app, model.AgentPatch{StopGate: ptr(true)})
	if gate := b.StopAnswer(step); !strings.Contains(gate, "Login form works") {
		t.Fatalf("StopAnswer with the gate on = %q, want the gate text", gate)
	}
	// A step.enter by the orchestrator is not Kira's: wait for the queued reminder.
	var rem []adewire.TimelineEvent
	testx.WaitUntil(t, waitFor, func() bool {
		rem = rem[:0]
		for _, e := range kiraEventsNow(t, f.app, f.task.ID) {
			if e.Kind == adewire.EventReminderSent {
				rem = append(rem, e)
			}
		}
		return len(rem) > 0
	})
	if len(rem) != 1 || rem[0].Reminder != adewire.ReminderStep || rem[0].Step != "Ship" {
		t.Fatalf("reminder.sent = %+v, want one step reminder for Ship", rem)
	}
	if n := len(stopReminders(t, f)); n != 0 {
		t.Fatalf("%d stop.reminder events with the gate on, want none", n)
	}
}

func TestKiraTimelineCrash(t *testing.T) {
	three := 3
	f := newTaskFixture(t, []fakeagent.Action{{Exit: &three}})
	l := f.start(t, "feat/api-crash")
	waitSession(t, f.app, l.SessionID, "stopped")
	evs := kiraEvents(t, f.app, f.taskID, adewire.EventSessionEnd)
	end := evs[slices.IndexFunc(evs, func(e adewire.TimelineEvent) bool { return e.Kind == adewire.EventSessionEnd })]
	if end.Ended != adewire.SessionCrashed || end.Code != 3 {
		t.Fatalf("end = %+v, want crashed with exit 3", end)
	}
}
