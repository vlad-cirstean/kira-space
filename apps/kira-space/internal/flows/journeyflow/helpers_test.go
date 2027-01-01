package journeyflow_test

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

var ctx = context.Background()

const waitFor = 20 * time.Second

func claude(app *wireapp.App, actions ...fakeagent.Action) {
	app.Scenario(fakeagent.Scenario{Claude: map[string][]fakeagent.Action{"*": actions}})
}

func importRepo(t *testing.T, app *wireapp.App, dir string) model.CodeRepo {
	t.Helper()
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: dir})
	if err != nil {
		t.Fatalf("ImportRepo %s: %v", dir, err)
	}
	return rec
}

// cloneWithMain returns a clone at dir of a fresh bare remote with one commit on main.
func cloneWithMain(app *wireapp.App, dir string) (*rig.Repo, *rig.Bare) {
	name := filepath.Base(dir)
	bare := app.NewBare(name + "-remote")
	seed := app.NewRepo(name + "-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	return bare.Clone(dir), bare
}

// archivedHistory is the archived tasks, read apart from the board.
func archivedHistory(t *testing.T, app *wireapp.App) []adewire.HistoryEntry {
	t.Helper()
	r, err := app.W.AdeTask.History(ctx)
	if err != nil {
		t.Fatalf("History: %v", err)
	}
	return r.History
}

func board(t *testing.T, app *wireapp.App) adewire.Board {
	t.Helper()
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatalf("Board: %v", err)
	}
	return b
}

func branchOf(t *testing.T, b adewire.Board, taskID, repoID string) adewire.Branch {
	t.Helper()
	for _, br := range b.Branches {
		if br.TaskID == taskID && br.CodeRepoID == repoID {
			return br
		}
	}
	t.Fatalf("board has no branch of task %s in repo %s", taskID, repoID)
	return adewire.Branch{}
}

func taskOf(t *testing.T, b adewire.Board, taskID string) adewire.Task {
	t.Helper()
	for _, tk := range b.Tasks {
		if tk.ID == taskID {
			return tk
		}
	}
	t.Fatalf("board has no task %s", taskID)
	return adewire.Task{}
}

// gitCmd is git in dir with the environment of the app's own git: its identity and no other
// config.
func gitCmd(app *wireapp.App, dir string, args ...string) *exec.Cmd {
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	for name, value := range app.Dirs.Env() {
		cmd.Env = append(cmd.Env, name+"="+value)
	}
	return cmd
}

func gitOut(t *testing.T, app *wireapp.App, dir string, args ...string) string {
	t.Helper()
	out, err := gitCmd(app, dir, args...).CombinedOutput()
	if err != nil {
		t.Fatalf("git %s in %s: %v\n%s", strings.Join(args, " "), dir, err, out)
	}
	return strings.TrimSpace(string(out))
}

func exists(p string) bool { _, err := os.Stat(p); return err == nil }
