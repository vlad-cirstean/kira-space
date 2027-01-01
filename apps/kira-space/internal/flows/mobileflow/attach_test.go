package mobileflow_test

import (
	"net/http"
	"os/exec"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const attachScenario = "mobile-attach-worktree"

// A worktree found beside a running session waits as unattached on the phone's board; the write
// flag alone attaches it. Contract mobile-attach-worktree: tests/mobile/passive-git.spec.ts renders
// the same board and posts the same args.
func TestPhoneAttachWorktree(t *testing.T) {
	f := newFixture(t)
	app := f.app
	f.startSession(t)
	p, deviceID := pairedPhone(t, f)
	setWrite := func(on bool) {
		t.Helper()
		if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: on}); err != nil {
			t.Fatal(err)
		}
	}
	// Open the repo's watcher the way the window does.
	f.board(t)

	wt := filepath.Join(app.Work, "elsewhere", "api")
	add := exec.Command("git", "-C", filepath.Join(app.Work, "api"), "worktree", "add", "-q", "-b", "feat/found", wt, "main")
	for name, value := range app.Dirs.Env() {
		add.Env = append(add.Env, name+"="+value)
	}
	if out, err := add.CombinedOutput(); err != nil {
		t.Fatalf("worktree add: %v\n%s", err, out)
	}
	var un adewire.UnattachedWorktree
	testx.WaitUntil(t, waitFor, func() bool {
		got := f.board(t).Unattached
		if len(got) != 1 {
			return false
		}
		un = got[0]
		return true
	})
	if un.Path != wt || un.Branch != "feat/found" || len(un.Candidates) != 1 || un.Candidates[0] != f.task.ID {
		t.Fatalf("unattached = %+v, want feat/found at %s for the task", un, wt)
	}
	r := p.get("/api/ade/board")
	if r.Status != http.StatusOK {
		t.Fatalf("GET board = %d %s", r.Status, r.Body)
	}
	app.Contract(t, attachScenario, "http:GET /api/ade/board#unattached", r.raw(t), taskMasks, flowtest.Mask("seenAt"))

	args := adewire.AttachWorktreeArgs{TaskID: f.task.ID, CodeRepoID: un.CodeRepoID, Path: wt}
	setWrite(false)
	if r := p.post("/api/ade/worktrees/attach", args); r.Status != http.StatusForbidden || r.code(t) != "E_WRITE_OFF" {
		t.Fatalf("attach without write = %d %s", r.Status, r.Body)
	}
	if len(f.board(t).Unattached) != 1 {
		t.Fatal("a refused attach took the worktree")
	}
	setWrite(true)
	if r := p.post("/api/ade/worktrees/attach", map[string]string{}); r.Status != http.StatusBadRequest {
		t.Fatalf("attach without a path = %d %s, want 400", r.Status, r.Body)
	}
	if r := p.send(http.MethodPost, "/api/ade/worktrees/attach", args, "0198a3b4-0000-7000-8000-000000000031"); r.Status != http.StatusOK {
		t.Fatalf("attach = %d %s", r.Status, r.Body)
	}
	app.Contract(t, attachScenario, "args:POST /api/ade/worktrees/attach", args, taskMasks)

	b := f.board(t)
	var row *adewire.Branch
	for i := range b.Branches {
		if b.Branches[i].TaskID == f.task.ID && b.Branches[i].Name == "feat/found" {
			row = &b.Branches[i]
		}
	}
	if row == nil || row.Worktree != wt || len(b.Unattached) != 0 {
		t.Fatalf("board after attach = row %+v, unattached %+v, want the row at %s", row, b.Unattached, wt)
	}
}
