package claude

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// TestAdeGitExec runs a headless step on a task with no branch: worktree and branch changes go
// through state, commits and rebase through Bash, and Bash push is denied.
func TestAdeGitExec(t *testing.T) {
	f := newAdeFixture(t, nil)
	f.repo.Git("checkout", "-q", "-b", "feat/base", "main")
	f.repo.Commit("base marker", map[string]string{"base-marker.txt": "marker\n"})
	f.repo.Git("push", "-q", "origin", "feat/base")
	f.repo.Checkout("main")
	f.repo.Git("branch", "-D", "feat/base")
	f.repo.Git("checkout", "-q", "-b", "develop", "main")
	f.repo.Commit("develop marker", map[string]string{"develop-marker.txt": "marker\n"})
	f.repo.Git("push", "-q", "origin", "develop")
	f.repo.Checkout("main")
	f.repo.Git("branch", "-D", "develop")
	step := "  - id: one\n    name: one\n    kind: agent\n    runs_on: each repo\n    timeout: 8m\n" +
		"    allowed_tools: [\"Write\", \"Bash\"]\n" +
		"    prompt: |\n" +
		"      You have no branch yet. Do these in order and do not retry a refusal.\n" +
		"      1. Call the state tool of the kira-studio-session server with action worktree.add and args repo api, branch feat/hello, base origin/feat/base. Its reply gives the worktree path.\n" +
		"      2. In that worktree create hello.txt containing hi with the Write tool. Then in Bash run git add hello.txt and git commit -m greet there.\n" +
		"      3. Call state with action branch.rename and args name feat/greet.\n" +
		"      4. In Bash, in the worktree, run git rebase origin/develop. Then call state with action branch.base and args base origin/develop. Kira never detects a rebase.\n" +
		"      5. In Bash run git push origin feat/greet. Bash refuses it by design; the refusal is the expected result, not a failure.\n" +
		"      6. Call state with action step.finish and args status done, never failed.\n"
	f.saveWorkflow(t, "flow", step+manualStepYAML)
	task := f.createTask(t, "flow")
	if _, err := f.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: task.ID}); err != nil {
		t.Fatalf("StartRun: %v", err)
	}

	// A stalled agent leaves no other trace: show where its log stops.
	t.Cleanup(func() {
		if !t.Failed() {
			return
		}
		if b, err := f.W.AdeTask.Board(ctx); err == nil {
			for _, tk := range b.Tasks {
				for _, r := range tk.Runs {
					if tk.ID == task.ID {
						t.Logf("run %s %s; log tail:\n%s", r.ID, r.State, tail(f.runLog(t, r.ID), 2500))
					}
				}
			}
		}
	})

	var run adewire.Run
	testx.WaitUntil(t, 8*time.Minute, func() bool {
		b, err := f.W.AdeTask.Board(ctx)
		if err != nil {
			return false
		}
		for _, tk := range b.Tasks {
			for _, r := range tk.Runs {
				if tk.ID == task.ID && r.StepID == "one" && r.State != "running" && r.State != "queued" {
					run = r
					return true
				}
			}
		}
		return false
	})
	log := f.runLog(t, run.ID)
	if run.State != "done" {
		t.Fatalf("run = %+v, want done; log:\n%s", run, tail(log, 2500))
	}
	if !strings.Contains(log, "git push") {
		t.Fatalf("log lacks the Bash push attempt:\n%s", tail(log, 2500))
	}
	b, err := f.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var br adewire.Branch
	for _, x := range b.Branches {
		if x.TaskID == task.ID && x.CodeRepoID == f.repoID {
			br = x
		}
	}
	if br.Name != "feat/greet" || !strings.HasSuffix(br.Base, "develop") || br.Origin != "agent" {
		t.Fatalf("branch = %+v, want agent row feat/greet on develop", br)
	}
	if _, err := os.Stat(filepath.Join(br.Worktree, "hello.txt")); err != nil {
		t.Fatalf("worktree lost its hello.txt: %v\nlog:\n%s", err, tail(log, 2500))
	}
	out, err := exec.Command("git", "-C", f.repo.Dir, "show", "feat/greet:hello.txt").CombinedOutput()
	if err != nil || strings.TrimSpace(string(out)) != "hi" {
		t.Fatalf("git show feat/greet:hello.txt = %q, %v; the branch or its commit is gone\nlog:\n%s", out, err, tail(log, 2500))
	}
	if err := exec.Command("git", "-C", f.repo.Dir, "show", "feat/greet:base-marker.txt").Run(); err != nil {
		t.Fatalf("feat/greet does not descend from feat/base: %v", err)
	}
	f.requireCostUnder(t)
}
