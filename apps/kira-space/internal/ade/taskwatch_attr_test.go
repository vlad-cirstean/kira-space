package ade

import (
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
)

// A save applies as the sole live agent only inside its tool window; a user's external-editor
// save outside it stays external. No hook signal for the agent keeps the old attribution.
func TestTaskWatchAttribution(t *testing.T) {
	tr, _, live, clock := newTestTracker(t)
	res := composeAndSpawn(t, tr, live, PrepareArgs{TaskID: "t1", Cwd: "/repo"})
	sessions, _ := listSessions(tr)
	rec := sessions[0].ID

	b := &TaskBoard{}
	b.deps.Tracker = tr
	tw := &taskWatch{b: b, callers: map[string]*callerRef{}, paths: map[string]agentmcp.SpaceCall{}}
	tw.deb = fileservice.NewDebouncer(time.Hour, time.Hour, func() {})
	t.Cleanup(tw.deb.Stop)
	call := agentmcp.SpaceCall{TaskID: "t1", SessionID: rec}
	tw.callers[callerKey(call)] = &callerRef{call: call, n: 1}

	tw.queue("notes/a.md") // no tool event yet: unknown, applies as the agent
	if _, ok := tw.paths["notes/a.md"]; !ok {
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
		if _, ok := tw.paths[rel]; !ok {
			t.Fatalf("%s not attributed to the agent inside its tool window", rel)
		}
	}
	if _, ok := tw.paths["notes/user.md"]; ok {
		t.Fatal("external save attributed to the agent")
	}
	if tw.outside != 1 {
		t.Fatalf("outside = %d, want 1", tw.outside)
	}
}

// With several live agents a save goes to the one whose tool window is open, never to a banner.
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
	tw := &taskWatch{b: board, callers: map[string]*callerRef{}, paths: map[string]agentmcp.SpaceCall{}}
	tw.deb = fileservice.NewDebouncer(time.Hour, time.Hour, func() {})
	t.Cleanup(tw.deb.Stop)
	for _, rec := range sessions {
		call := agentmcp.SpaceCall{TaskID: "t1", SessionID: rec.ID}
		tw.callers[callerKey(call)] = &callerRef{call: call, n: 1}
	}
	tr.HandleEvent(harness.AgentEvent{TerminalID: a.TerminalID, Event: harness.EventToolStart, ToolName: "Write", ToolUseID: "u1"})
	tr.HandleEvent(harness.AgentEvent{TerminalID: b.TerminalID, Event: harness.EventToolStart, ToolName: "Write", ToolUseID: "u2"})
	tr.HandleEvent(harness.AgentEvent{TerminalID: a.TerminalID, Event: harness.EventToolEnd, ToolUseID: "u1"})
	clock.advance(toolWindowGrace + time.Second)
	tw.queue("notes/b.md")
	got, ok := tw.paths["notes/b.md"]
	var want string
	for _, rec := range sessions {
		if rec.TerminalID == b.TerminalID {
			want = rec.ID
		}
	}
	if !ok || got.SessionID != want {
		t.Fatalf("save credited to %q (queued %v), want the session %q with the open tool call", got.SessionID, ok, want)
	}
}
