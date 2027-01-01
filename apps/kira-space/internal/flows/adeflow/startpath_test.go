package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// An edited Start message that carries the dialog's predicted worktree path reaches the agent with
// the folder the server created.
func TestStartMessageGetsCreatedWorktree(t *testing.T) {
	f, _, br := newRbFx(t)
	predicted := strings.TrimRight(board(t, f.app).WorktreeBasePath, "/") + "/api/a"
	l, err := f.app.W.AdeTask.StartBranch(ctx, adewire.StartBranchArgs{BranchID: br.ID, Message: "edited note, work in " + predicted})
	if err != nil {
		t.Fatal(err)
	}
	if l.Cwd == "" || l.Cwd == predicted {
		t.Fatalf("cwd = %q, want a created wt_ folder", l.Cwd)
	}
	openLaunch(t, f.app, l)
	var args string
	testx.WaitUntil(t, waitFor, func() bool {
		files, _ := filepath.Glob(filepath.Join(f.app.FakeDir, "*.args"))
		for _, p := range files {
			if raw, _ := os.ReadFile(p); strings.Contains(string(raw), "edited note") {
				args = string(raw)
				return true
			}
		}
		return false
	})
	if !strings.Contains(args, "work in "+l.Cwd) || strings.Contains(args, predicted) {
		t.Fatalf("agent message = %q, want the created folder %s", args, l.Cwd)
	}
}
