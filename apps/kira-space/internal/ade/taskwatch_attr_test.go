package ade

import (
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
)

// A save applies as the sole live agent only inside its tool window; a user's external-editor
// save outside it applies as nobody's. No hook signal for the agent keeps the old attribution.
func TestTaskWatchAttribution(t *testing.T) {
	tr, _, live, clock := newTestTracker(t)
	res := composeAndSpawn(t, tr, live, PrepareArgs{TaskID: "t1", Cwd: "/repo"})
	sessions, _ := listSessions(tr)
	rec := sessions[0].ID

	b := &TaskBoard{}
	b.deps.Tracker = tr
	tw := &taskWatch{b: b, callers: map[string]*callerRef{}, paths: map[string]attribution{}}
	tw.deb = fileservice.NewDebouncer(time.Hour, time.Hour, func() {})
	t.Cleanup(tw.deb.Stop)
	call := agentmcp.SpaceCall{TaskID: "t1", SessionID: rec}
	tw.callers[callerKey(call)] = &callerRef{call: call, n: 1}

	tw.queue("notes/a.md") // no tool event yet: unknown, applies as the agent
	if got, ok := tw.paths["notes/a.md"]; !ok || got.outside || got.call.SessionID != rec {
		t.Fatal("save with no hook signal not attributed to the agent")
	}

	tr.HandleEvent(harness.AgentEvent{TerminalID: res.TerminalID, Event: harness.EventToolStart, ToolName: "Write", ToolUseID: "u1"})
	clock.advance(toolWindowGrace + time.Second)
	tw.queue("notes/b.md")
	tr.HandleEvent(harness.AgentEvent{TerminalID: res.TerminalID, Event: harness.EventToolEnd, ToolUseID: "u1"})
	tw.queue("notes/c.md") // just after the call ends: event lag, still the agent
	clock.advance(toolWindowGrace + time.Second)
	tw.queue("notes/user.md") // user's editor, no tool running
	for _, rel := range []string{"notes/b.md", "notes/c.md"} {
		if got, ok := tw.paths[rel]; !ok || got.outside || got.call.SessionID != rec {
			t.Fatalf("%s not attributed to the agent inside its tool window", rel)
		}
	}
	if got, ok := tw.paths["notes/user.md"]; !ok || !got.outside {
		t.Fatalf("external save = %+v (queued %v), want outside", got, ok)
	}
}

// Two open windows leave the writer unknown, never dropped; a save names the sole open one again.
// Outside every window a save is queued as outside and never displaces an agent's.
func TestTaskWatchSeveralWriters(t *testing.T) {
	tr, _, live, clock := newTestTracker(t)
	a := composeAndSpawn(t, tr, live, PrepareArgs{TaskID: "t1", Cwd: "/repo", Name: "a"})
	b := composeAndSpawn(t, tr, live, PrepareArgs{TaskID: "t1", Cwd: "/repo", Name: "b"})
	sessions, _ := listSessions(tr)
	if len(sessions) != 2 {
		t.Fatalf("sessions = %d, want 2", len(sessions))
	}
	board := &TaskBoard{}
	board.deps.Tracker = tr
	tw := &taskWatch{b: board, taskID: "t1", callers: map[string]*callerRef{}, paths: map[string]attribution{}}
	tw.deb = fileservice.NewDebouncer(time.Hour, time.Hour, func() {})
	t.Cleanup(tw.deb.Stop)
	ids := map[string]string{}
	for _, rec := range sessions {
		ids[rec.TerminalID] = rec.ID
		call := agentmcp.SpaceCall{TaskID: "t1", SessionID: rec.ID}
		tw.callers[callerKey(call)] = &callerRef{call: call, n: 1}
	}
	expect := func(rel, session string, outside bool) {
		t.Helper()
		got, ok := tw.paths[rel]
		if !ok || got.outside != outside || got.call.SessionID != session {
			t.Fatalf("%s = %+v (queued %v), want session %q outside %v", rel, got, ok, session, outside)
		}
	}

	tw.queue("notes/silent.md") // no hook signal from either
	expect("notes/silent.md", "", false)

	tr.HandleEvent(harness.AgentEvent{TerminalID: a.TerminalID, Event: harness.EventToolStart, ToolName: "Write", ToolUseID: "u1"})
	tr.HandleEvent(harness.AgentEvent{TerminalID: b.TerminalID, Event: harness.EventToolStart, ToolName: "Write", ToolUseID: "u2"})
	tw.queue("notes/both.md")
	expect("notes/both.md", "", false)

	tr.HandleEvent(harness.AgentEvent{TerminalID: a.TerminalID, Event: harness.EventToolEnd, ToolUseID: "u1"})
	clock.advance(toolWindowGrace + time.Second)
	tw.queue("notes/b.md")
	expect("notes/b.md", ids[b.TerminalID], false)

	tr.HandleEvent(harness.AgentEvent{TerminalID: b.TerminalID, Event: harness.EventToolEnd, ToolUseID: "u2"})
	clock.advance(toolWindowGrace + time.Second)
	tw.queue("notes/user.md")
	expect("notes/user.md", "", true)
	tw.queue("notes/b.md")
	expect("notes/b.md", ids[b.TerminalID], false)
}
