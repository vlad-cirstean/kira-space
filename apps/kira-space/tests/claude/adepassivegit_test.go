package claude

import (
	"path/filepath"
	"testing"
	"time"

	coreade "github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
)

// TestAdePassiveGit has a session switch branches, add a worktree in its task folder and push in
// Bash only: Kira's board follows from git, with no state call.
func TestAdePassiveGit(t *testing.T) {
	f := newAdeFixture(t, allowShell)
	task := f.createTask(t, "Real passive git")
	launch, mark := f.openOrchestrator(t, task, "feat/start")
	extra := filepath.Join(coreade.TaskWorktreeRoot(f.Home, task.ID), "extra", "api")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: "Do these in Bash, in order, and do not retry a refusal. " +
		"1. Run git switch -c feat/switched. " +
		"2. Run git worktree add " + extra + " -b feat/extra main. " +
		"3. Run git -C " + extra + " commit --allow-empty -m extra, then git -C " + extra + " push origin feat/extra. " +
		"4. Reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)

	f.waitScreen(t, time.Minute, mark, launch.TerminalID, "rows follow the Bash git", func() bool {
		var switched, pushed bool
		b, err := f.W.AdeTask.Board(ctx)
		if err != nil {
			return false
		}
		for _, br := range b.Branches {
			if br.TaskID != task.ID {
				continue
			}
			switched = switched || br.Name == "feat/switched"
			pushed = pushed || (br.Name == "feat/extra" && br.Worktree == extra && br.RemoteTip != "" && br.RemoteTip == br.Tip)
		}
		return switched && pushed
	})
	tl := f.timelineOf(t, task.ID)
	var pushes int
	for _, e := range tl.Events {
		if e.Kind == adewire.EventPush && e.Branch == "feat/extra" {
			pushes++
		}
	}
	if pushes != 1 {
		t.Fatalf("push events for feat/extra = %d, want 1: %+v", pushes, tl.Events)
	}
	f.requireCostUnder(t)
}
