package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// J-RUN-032: one session calls state with valid and invalid input interleaved.
func TestStateToolInvalidInput(t *testing.T) {
	calls := []fakeagent.MCPCall{
		stateCall("repo.declare", map[string]any{"repos": []any{"no-such-repo"}}), // 1 invalid: removed action
		stateCall("worktree.remove", map[string]any{"repo": "api"}),               // 1 invalid: removed action
		stateCall("operation.cancel", map[string]any{}),                           // 1 invalid: no opId
		stateCall("note.add", map[string]any{"text": "checked"}),                  // 1 done: a valid call after invalid ones
	}
	f := newTaskFixture(t, []fakeagent.Action{{MCP: calls, Name: ""}})
	app := f.app
	refsBefore := gitOut(t, f.repo.Dir, "branch", "--list", "--format=%(refname)")
	f.start(t, "feat/api-tools")

	for _, name := range []string{"mcp-repo.declare-1.json", "mcp-worktree.remove-1.json", "mcp-operation.cancel-1.json"} {
		reply, errText := stateReply(t, app, name)
		if errText != "" {
			t.Errorf("%s: MCP error %q, want an invalid item: a bad call is never an error", name, errText)
			continue
		}
		it := replyItem(t, reply)
		if it["status"] != "invalid" || it["fix"] == nil || it["fix"] == "" {
			t.Errorf("%s item = %v, want invalid with a fix", name, it)
		}
		fix, _ := it["fix"].(string)
		if name == "mcp-repo.declare-1.json" && !strings.Contains(fix, "agent.spawn") {
			t.Errorf("repo.declare fix = %q, want it to name agent.spawn", fix)
		}
		if name == "mcp-worktree.remove-1.json" && !strings.Contains(fix, "git worktree remove in Bash") {
			t.Errorf("worktree.remove fix = %q, want it to name Bash", fix)
		}
	}
	if reply, errText := stateReply(t, app, "mcp-note.add-1.json"); errText != "" || replyItem(t, reply)["status"] != "done" {
		t.Errorf("note.add = %v %q, want done", reply, errText)
	}
	// State unchanged: the only new ref is the session's own branch.
	refsAfter := gitOut(t, f.repo.Dir, "branch", "--list", "--format=%(refname)")
	for _, line := range strings.Split(refsAfter, "\n") {
		if !strings.Contains(refsBefore, line) && line != "refs/heads/feat/api-tools" {
			t.Errorf("unexpected branch ref %s created by refused tool calls", line)
		}
	}
}

// message.send and agent.spawn take 32 KiB, note.add 1 MiB; over-long text is refused, never
// truncated. The fake agent's script rides one environment variable, which bounds the sizes here.
func TestStateTextCaps(t *testing.T) {
	big := func(n int) string { return strings.Repeat("a", n) }
	calls := []fakeagent.MCPCall{
		stateCall("message.send", map[string]any{"to": "user", "text": big(18 << 10)}),                     // 1 done
		stateCall("message.send", map[string]any{"to": "user", "text": big(agentmcp.MaxMessageBytes + 1)}), // 2 invalid
		stateCall("note.add", map[string]any{"text": big(40 << 10)}),                                       // 1 done
		stateCall("agent.spawn", map[string]any{"name": "helper", "repo": "api", "prompt": big(18 << 10)}), // 1 done
	}
	f := newSupFixture(t, []fakeagent.Action{{MCP: calls}, {WaitFile: filepath.Join(t.TempDir(), "never")}})
	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	if _, err := tools(t, f.app).LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: "impl", Worktree: wt, Prompt: "go"}); err != nil {
		t.Fatalf("agent.spawn impl: %v", err)
	}
	item := func(name string) map[string]any {
		reply, errText := stateReply(t, f.app, name)
		if errText != "" {
			t.Fatalf("%s: MCP error %q", name, errText)
		}
		return replyItem(t, reply)
	}
	if it := item("mcp-message.send-1.json"); it["status"] != "done" || it["message"] != "Sent." {
		t.Errorf("18 KiB message.send to user = %v, want done: Sent.", it)
	}
	if it := item("mcp-message.send-2.json"); it["status"] != "invalid" || !strings.Contains(it["message"].(string), "1 to 32768 bytes") {
		t.Errorf("33 KiB message.send = %v, want invalid naming 1 to 32768 bytes", it)
	}
	if it := item("mcp-note.add-1.json"); it["status"] != "done" {
		t.Errorf("40 KiB note.add = %v, want done", it)
	}
	if it := item("mcp-agent.spawn-1.json"); it["status"] == "invalid" {
		t.Errorf("18 KiB agent.spawn prompt = %v, want accepted", it)
	}
}
