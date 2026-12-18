package ade

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
)

// The startup sweep deletes only what a quit left: never a folder a removal of this run holds or a
// failed restore marked.
func TestSweepTrashKeepsLiveAndMarked(t *testing.T) {
	home := t.TempDir()
	b := &TaskBoard{}
	b.deps.HomeDir = home
	dir := TrashDir(home)
	for _, name := range []string{"stale", "live", "marked"} {
		if err := os.MkdirAll(filepath.Join(dir, name), 0o755); err != nil {
			t.Fatal(err)
		}
	}
	if err := os.WriteFile(filepath.Join(dir, "marked", gitsession.TrashKeepMarker), nil, 0o600); err != nil {
		t.Fatal(err)
	}
	b.trashLive.Store(filepath.Join(dir, "live"), true)
	b.sweepTrash()
	for name, want := range map[string]bool{"stale": false, "live": true, "marked": true} {
		if _, err := os.Stat(filepath.Join(dir, name)); (err == nil) != want {
			t.Errorf("%s kept = %v, want %v", name, err == nil, want)
		}
	}
}
