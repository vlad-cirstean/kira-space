package termflow_test

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func agentPid(t *testing.T, app *wireapp.App) int {
	t.Helper()
	var pid int
	testx.WaitUntil(t, waitFor, func() bool {
		files, _ := filepath.Glob(filepath.Join(app.FakeDir, "*-1.pid"))
		if len(files) != 1 {
			return false
		}
		raw, _ := os.ReadFile(files[0])
		n, err := strconv.Atoi(strings.TrimSpace(string(raw)))
		pid = n
		return err == nil && n > 0
	})
	return pid
}

// An agent terminal runs on the runner like a local one: Close hangs the agent up and the window
// sees the exit; the agent is gone afterwards.
func TestRunnerAgentTerminalClose(t *testing.T) {
	app := wireapp.New(t, wireapp.WithRunner())
	hold := filepath.Join(t.TempDir(), "hold")
	app.Scenario(fakeagent.Scenario{Claude: map[string][]fakeagent.Action{"*": {{WaitFile: hold}, {Name: "done"}}}})
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: "agent-1", WindowKey: window, Cwd: app.Home, Cols: 100, Rows: 30,
		Command: "claude", LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatal(err)
	}
	pid := agentPid(t, app)
	if err := app.W.Terminal.Resize(terminal.ResizeArgs{TerminalID: "agent-1", Cols: 120, Rows: 40}); err != nil {
		t.Fatal(err)
	}
	if err := app.W.Terminal.Close(terminal.CloseArgs{TerminalID: "agent-1"}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { _, ok := exitEvent(t, app, "agent-1"); return ok })
	testx.WaitUntil(t, 5*time.Second, func() bool { return syscall.Kill(pid, 0) != nil })
}
