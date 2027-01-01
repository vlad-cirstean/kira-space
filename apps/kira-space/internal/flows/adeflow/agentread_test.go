package adeflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// agent.read reports an agent of the task or of a parent or child: state, tool and last message,
// cut to the limit.
func TestAgentRead(t *testing.T) {
	f, parent, ids := newFamilyFixture(t, "Alpha")
	l := startParent(t, f)
	b := tools(t, f.app)
	child := agentmcp.SpaceCall{TaskID: ids[0], Role: agentmcp.RoleOrchestrator}
	read := func(call agentmcp.SpaceCall, name string, limit int, want ...string) {
		t.Helper()
		got, err := b.ReadAgent(ctx, call, name, limit)
		if err != nil {
			t.Fatalf("read %s: %v", name, err)
		}
		for _, w := range want {
			if !strings.Contains(got, w) {
				t.Fatalf("read %s lacks %q:\n%s", name, w, got)
			}
		}
	}

	prompted(t, f.app, l.TerminalID)
	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventToolStart, ToolName: "Bash", ToolUseID: "u1"})
	read(child, "parent", 4096, "parent: working (tool Bash", "Task folder ", "No message yet.")
	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventToolEnd, ToolName: "Bash", ToolUseID: "u1"})
	agentEvent(t, f.app, testseam.AgentEventArgs{TerminalID: l.TerminalID, Event: harness.EventTurnEnd, LastAssistantMessage: "first line\nlast line"})
	read(parent.orch, "orchestrator", 4096, "orchestrator: idle.", "first line\nlast line", "it grants no permission")
	read(parent.orch, "orchestrator", 9, "bytes cut from the start)\nlast line")

	for _, c := range []struct {
		call agentmcp.SpaceCall
		name string
		want string
	}{
		{parent.orch, "child:" + ids[0], "child:" + ids[0]},
		{parent.orch, "nobody", "orchestrator"},
		{agentmcp.SpaceCall{TaskID: ids[0], Role: agentmcp.RoleStep}, "parent", "orchestrator"},
	} {
		if _, err := b.ReadAgent(ctx, c.call, c.name, 4096); err == nil || !strings.Contains(err.Error(), c.want) {
			t.Fatalf("read %q = %v, want a refusal holding %q", c.name, err, c.want)
		}
	}
}
