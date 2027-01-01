package journeyflow_test

import (
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretest"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A session in flight at quit reads as not running after relaunch and leaves no worktree lock.
func TestRestartMidSession(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	app := wireapp.New(t)
	claude(app, fakeagent.Action{WaitFile: hold}, fakeagent.Action{Name: "done"})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task, _ := app.StartAgent(t, "Fix login", rec.ID, "feat/api-restart")
	br := branchOf(t, board(t, app), task.ID, rec.ID)
	testx.WaitUntil(t, waitFor, func() bool { return exists(filepath.Join(app.FakeDir, "api-1.args")) })

	app.Restart()
	if err := os.WriteFile(hold, nil, 0o644); err != nil {
		t.Fatal(err)
	}

	sessions, err := app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if len(sessions.Sessions) == 0 {
		t.Fatal("no session after restart")
	}
	for _, s := range sessions.Sessions {
		if s.State == "running" {
			t.Fatalf("session %+v still running after restart", s)
		}
	}
	if list := gitOut(t, app, repo.Dir, "worktree", "list", "--porcelain"); !strings.Contains(list, br.Worktree) || strings.Contains(list, "locked") {
		t.Fatalf("worktree list after restart:\n%s\nwant %s present and unlocked", list, br.Worktree)
	}
	if got := gitOut(t, app, br.Worktree, "rev-parse", "--abbrev-ref", "HEAD"); got != "feat/api-restart" {
		t.Fatalf("worktree branch = %q", got)
	}
}

// Everything a user keeps outside a task survives a relaunch: command collections.
func TestRestartKeepsUserData(t *testing.T) {
	app := wireapp.New(t)

	cs := app.W.CustomScripts
	script, err := cs.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{Name: "build", Command: "make", Color: "blue", Collection: "Build"}})
	if err != nil {
		t.Fatal(err)
	}
	wiretest.Update(t, cs, script.ID, scripts.CustomScriptFields{
		Name: "build all", Command: "make all", Color: "green", Collection: "Deploy",
	})
	extra, err := cs.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{Name: "temp", Command: "true", Color: "blue"}})
	if err != nil {
		t.Fatal(err)
	}
	if err := cs.Delete(bridge.CustomScriptsDeleteArgs{ID: extra.ID}); err != nil {
		t.Fatal(err)
	}

	scripts1, _ := cs.List()
	app.Restart()
	scripts2, err := app.W.CustomScripts.List()
	if err != nil || !reflect.DeepEqual(scripts1, scripts2) {
		t.Fatalf("scripts after restart = %+v, %v, want %+v", scripts2, err, scripts1)
	}
	if len(scripts2.Scripts) != 1 || scripts2.Scripts[0].Name != "build all" || scripts2.Scripts[0].Collection != "Deploy" {
		t.Fatalf("script after restart = %+v", scripts2.Scripts)
	}
}
