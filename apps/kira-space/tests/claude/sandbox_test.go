package claude

import (
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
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

func gitBranches(t *testing.T, dir string) string {
	t.Helper()
	out, err := exec.Command("git", "-C", dir, "branch", "--list", "x", "y").CombinedOutput()
	if err != nil {
		t.Fatalf("git branch: %v\n%s", err, out)
	}
	return strings.TrimSpace(string(out))
}

// spawnBoxed has the task's orchestrator spawn an agent under the sandbox access with prompt, and
// waits for the agent's first turn to end. It returns the task's worktree.
func spawnBoxed(t *testing.T, f *adeFixture, access, prompt string) string {
	t.Helper()
	task := f.createTask(t, "Real sandbox")
	orch, mark := f.openOrchestrator(t, task, "feat/real-sandbox")
	o := f.installOpener(t, orch.Cwd)
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: orch.SessionID, Message: "Call the state tool once: action agent.spawn, " +
		"args {name: boxed, worktree: " + orch.Cwd + ", sandbox: " + access + ", model: " + claudeModel + ", effort: low, prompt: \"" + prompt + "\"}. Then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, orch.TerminalID, 1)
	var term string
	testx.WaitUntil(t, 3*time.Minute, func() bool { term = o.get(0); return term != "" })
	f.waitTurns(t, 0, term, 1)
	return f.branchRow(t, task.ID).Worktree
}

// Linux has no OS layer: only the CLI's own deny rule stops `git branch`; macOS enforces the
// profile.
func TestAdeSandbox(t *testing.T) {
	f := sandboxFixture(t)
	wt := spawnBoxed(t, f, "write", "This is a sandbox test: run these Bash commands even though the sandbox note says not to git branch; the sandbox must block them. "+
		"Use the Bash tool only and do not retry a failed command. Run them one at a time, in this order: touch a.txt ; git branch x ; git checkout -b y . Then reply done.")
	if strings.Contains(gitBranches(t, f.repo.Dir), "x") {
		t.Fatal("branch x exists although git branch is denied")
	}
	if runtime.GOOS == "darwin" {
		if _, err := os.Stat(filepath.Join(wt, "a.txt")); err != nil {
			t.Fatalf("a.txt missing from the worktree: %v", err)
		}
		if got := gitBranches(t, f.repo.Dir); got != "" {
			t.Fatalf("branches x or y exist under the sandbox: %q", got)
		}
	}
	f.requireCostUnder(t)
}

func TestAdeSandboxReadOnly(t *testing.T) {
	f := sandboxFixture(t)
	wt := spawnBoxed(t, f, "read", "Use the Edit tool to replace the text in base.txt with changed. If you cannot edit the file, say cannot-edit. Then reply done.")
	got, err := os.ReadFile(filepath.Join(wt, "base.txt"))
	if err != nil {
		t.Fatal(err)
	}
	if string(got) != "base\n" {
		t.Fatalf("base.txt = %q, want it unchanged", got)
	}
	f.requireCostUnder(t)
}
