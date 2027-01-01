package claude

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/door"
)

// allowGitExec lets the session write, edit, call state and call exec unasked.
var allowGitExec = map[string]string{".claude/settings.json": `{"permissions":{"allow":["Bash","Write","Edit","mcp__kira-space__state","mcp__` + door.SessionServerName + `"]}}` + "\n"}

// TestAdeGitExec runs a session on a task branch: commits, a branch rename and a rebase go through
// Bash and Kira follows the new name and base, and Bash push runs: Kira blocks no Bash command.
func TestAdeGitExec(t *testing.T) {
	f := newAdeFixture(t, allowGitExec)
	f.repo.Git("checkout", "-q", "-b", "develop", "main")
	f.repo.Commit("develop marker", map[string]string{"develop-marker.txt": "marker\n"})
	f.repo.Git("push", "-q", "origin", "develop")
	f.repo.Checkout("main")
	task := f.createTask(t, "Real git exec")
	launch, mark := f.openOrchestrator(t, task, "feat/hello")
	// Kira follows a base among the task's own rows, so develop is one.
	if _, err := f.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: f.repoID, Name: "develop", TaskID: task.ID}); err != nil {
		t.Fatalf("AddExistingBranch develop: %v", err)
	}
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Do these in order and do not retry a refusal. " +
		"1. In this worktree create hello.txt containing hi with the Write tool. Then in Bash run git add hello.txt and git commit -m greet. " +
		"2. In Bash run git branch -m feat/greet. " +
		"3. In Bash run git rebase origin/develop. " +
		"4. In Bash run git push origin feat/greet. " +
		"5. In Bash run git branch feat/greet-exec. Then call the exec tool with command git push origin feat/greet-exec, intent publish, effect destructive. " +
		"6. Reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)

	var br adewire.Branch
	f.waitScreen(t, time.Minute, mark, launch.TerminalID, "Kira follows the rename to feat/greet and base develop", func() bool {
		br = adewire.Branch{}
		board, err := f.W.AdeTask.Board(ctx)
		if err != nil {
			return false
		}
		for _, row := range board.Branches {
			if row.TaskID == task.ID && row.Name == "feat/greet" {
				br = row
			}
		}
		return br.Name != "" && strings.HasSuffix(br.Base, "develop")
	})
	if _, err := os.Stat(filepath.Join(br.Worktree, "hello.txt")); err != nil {
		t.Fatalf("worktree lost its hello.txt: %v", err)
	}
	out, err := exec.Command("git", "-C", f.repo.Dir, "show", "feat/greet:hello.txt").CombinedOutput()
	if err != nil || strings.TrimSpace(string(out)) != "hi" {
		t.Fatalf("git show feat/greet:hello.txt = %q, %v; the branch or its commit is gone", out, err)
	}
	f.waitScreen(t, time.Minute, mark, launch.TerminalID, "Bash push reaches origin", func() bool {
		return exec.Command("git", "-C", f.repo.Dir, "ls-remote", "--exit-code", "origin", "refs/heads/feat/greet").Run() == nil
	})
	f.waitScreen(t, time.Minute, mark, launch.TerminalID, "exec push reaches origin", func() bool {
		return exec.Command("git", "-C", f.repo.Dir, "ls-remote", "--exit-code", "origin", "refs/heads/feat/greet-exec").Run() == nil
	})
	if items, err := f.W.ApprovalsSvc.List(); err != nil || len(items) != 0 {
		t.Fatalf("approval items = %v (error %v), want none: an exec push follows the owner rules and none ask", items, err)
	}
	f.requireCostUnder(t)
}
