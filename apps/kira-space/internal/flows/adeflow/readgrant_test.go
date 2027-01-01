package adeflow_test

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/harness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// asks posts the permission request Claude raises before tool touches path, and returns the reply:
// "" leaves the normal prompt up.
func (s briefSession) asks(t *testing.T, tool, key, path string) string {
	t.Helper()
	body, err := json.Marshal(map[string]any{
		"hook_event_name": "PermissionRequest", "session_id": "s1", "tool_name": tool,
		"tool_input": map[string]string{key: path},
	})
	if err != nil {
		t.Fatal(err)
	}
	return postDecision(t, s.sock, s.token, s.launch.TerminalID, string(body))
}

// A child made after the parent's launch is outside the session's directories: the parent's
// orchestrator may still read its folder without a prompt, and nothing else.
func TestParentReadsLaterChild(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "never")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newSupFixture(t, []fakeagent.Action{{WaitFile: hold}})
	setAgentRules(t, f.app, model.AgentPatch{ConfirmTaskCreate: ptr(false)})

	l, err := f.app.W.AdeTask.StartTask(ctx, adewire.StartTaskArgs{TaskID: f.task.ID})
	if err != nil {
		t.Fatal(err)
	}
	parent := openSession(t, f.app, l)
	made, err := tools(t, f.app).SpawnTask(ctx, f.orch, createArgs("Alpha", "manual", "the brief"))
	if err != nil {
		t.Fatalf("create_task: %v", err)
	}
	prompted(t, f.app, l.TerminalID)
	turnEnd(t, f.app, l.TerminalID)
	if _, err := f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: made.TaskID, Patch: adewire.TaskPatch{Done: ptr(true)}}); err != nil {
		t.Fatal(err)
	}
	waitRefs(t, f.app, map[string]bool{})
	_, rest, ok := strings.Cut(fakeInput(f.app), "Folder: ")
	if !ok {
		t.Fatalf("the finish note names no folder:\n%s", fakeInput(f.app))
	}
	dir := strings.TrimSuffix(strings.TrimSpace(strings.SplitN(rest, "\n", 2)[0]), ".")
	dir = strings.TrimSuffix(strings.Fields(dir)[0], ".")
	if info, err := os.Stat(dir); err != nil || !info.IsDir() {
		t.Fatalf("child folder %q: %v", dir, err)
	}
	handover := filepath.Join(dir, "handover.md")
	writeFile(t, handover, "done")
	other := filepath.Join(filepath.Dir(dir), "other-task", "handover.md")
	writeFile(t, other, "not yours")
	link := filepath.Join(dir, "link.md")
	if err := os.Symlink(other, link); err != nil {
		t.Fatal(err)
	}

	const allow = `{"hookSpecificOutput":{"decision":{"behavior":"allow"},"hookEventName":"PermissionRequest"}}`
	mark := len(agentEvents(t, f.app, l.TerminalID))
	for name, got := range map[string]string{
		"read":   parent.asks(t, "Read", "file_path", handover),
		"search": parent.asks(t, "Grep", "path", dir),
	} {
		if got != allow {
			t.Errorf("%s: answer = %q, want allow", name, got)
		}
	}
	for name, got := range map[string]string{
		"edit":           parent.asks(t, "Edit", "file_path", handover),
		"another task":   parent.asks(t, "Read", "file_path", other),
		"parent segment": parent.asks(t, "Read", "file_path", dir+"/../other-task/handover.md"),
		"link out":       parent.asks(t, "Read", "file_path", link),
		"missing":        parent.asks(t, "Read", "file_path", filepath.Join(dir, "absent.md")),
		"relative":       parent.asks(t, "Read", "file_path", "handover.md"),
	} {
		if got != "" {
			t.Errorf("%s: answer = %q, want none", name, got)
		}
	}
	if seen := agentEvents(t, f.app, l.TerminalID); len(seen) != mark {
		t.Fatalf("a permission request reached the listeners: %v", seen[mark:])
	}

	// A child folder that is itself a link grants nothing, whatever it points at.
	moved := dir + "-moved"
	if err := os.Rename(dir, moved); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(filepath.Dir(other), dir); err != nil {
		t.Fatal(err)
	}
	if got := parent.asks(t, "Read", "file_path", handover); got != "" {
		t.Errorf("linked child folder: answer = %q, want none", got)
	}
	if err := os.Remove(dir); err != nil {
		t.Fatal(err)
	}
	if err := os.Rename(moved, dir); err != nil {
		t.Fatal(err)
	}

	wt := branchOf(t, board(t, f.app), f.task.ID, f.repoID).Worktree
	if _, err := tools(t, f.app).LaunchAgent(ctx, f.orch, agentmcp.LaunchAgentArgs{Name: "helper", Worktree: wt}); err != nil {
		t.Fatal(err)
	}
	terminalID := f.opened[len(f.opened)-1]
	ask := testseam.AgentEventArgs{TerminalID: terminalID, Event: harness.EventReadRequest, ReadPath: handover}
	res, err := f.app.Test.AgentAnswer(ctx, ask)
	if err != nil {
		t.Fatal(err)
	}
	if got := res.Text; got != "" {
		t.Fatalf("a spawned agent's read was answered %q", got)
	}
}

func writeFile(t *testing.T, path, body string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
}
