package claude

import (
	"os"
	"path/filepath"
	"runtime"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// sandboxFixture runs the real enforcer: enforcing on macOS, "not enforced" elsewhere.
func sandboxFixture(t *testing.T) *adeFixture {
	t.Helper()
	return newAdeFixtureWith(t, allowDraft, flowharness.WithSandbox(agentsandbox.System()))
}

// spawnBoxed sets the task's sandbox to access, as the owner does in the launch menu, has the
// task's orchestrator spawn an agent and waits for the agent's first turn to end. The spawn has no
// sandbox argument: the agent reads the task's. It returns the task's worktree.
func spawnBoxed(t *testing.T, f *adeFixture, access, prompt string) string {
	t.Helper()
	task := f.createTask(t, "Real sandbox")
	orch, mark := f.openOrchestrator(t, task, "feat/real-sandbox")
	o := f.installOpener(t, orch.Cwd)
	if _, err := f.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: task.ID, Patch: adewire.TaskPatch{Sandbox: &adewire.LaunchSandbox{Access: access}}}); err != nil {
		t.Fatalf("UpdateTask sandbox: %v", err)
	}
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: orch.SessionID, Message: "Call the state tool once: action agent.spawn, " +
		"args {name: boxed, worktree: " + orch.Cwd + ", model: " + claudeModel + ", effort: low, prompt: \"" + prompt + "\"}. Then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, orch.TerminalID, 1)
	var term string
	testx.WaitUntil(t, 3*time.Minute, func() bool { term = o.get(0); return term != "" })
	f.waitTurns(t, 0, term, 1)
	return f.branchRow(t, task.ID).Worktree
}

// Linux has no OS layer; macOS enforces the profile: the worktree is writable, its parent is not.
func TestAdeSandbox(t *testing.T) {
	f := sandboxFixture(t)
	wt := spawnBoxed(t, f, adewire.SandboxWrite, "Use the Bash tool only and do not retry a failed command. Run these one at a time, in this order: "+
		"touch a.txt ; touch ../outside.txt. Then reply done.")
	if runtime.GOOS == "darwin" {
		if _, err := os.Stat(filepath.Join(wt, "a.txt")); err != nil {
			t.Fatalf("a.txt missing from the worktree: %v", err)
		}
		if _, err := os.Stat(filepath.Join(filepath.Dir(wt), "outside.txt")); err == nil {
			t.Fatal("outside.txt was written next to the worktree under the sandbox")
		}
	}
	f.requireCostUnder(t)
}

func TestAdeSandboxReadOnly(t *testing.T) {
	f := sandboxFixture(t)
	wt := spawnBoxed(t, f, adewire.SandboxRead, "Use the Edit tool to replace the text in base.txt with changed. If you cannot edit the file, say cannot-edit. Then reply done.")
	got, err := os.ReadFile(filepath.Join(wt, "base.txt"))
	if err != nil {
		t.Fatal(err)
	}
	if string(got) != "base\n" {
		t.Fatalf("base.txt = %q, want it unchanged", got)
	}
	f.requireCostUnder(t)
}
