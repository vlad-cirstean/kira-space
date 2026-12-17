package ade

import (
	"os"
	"path/filepath"
	"testing"
	"time"
)

func TestWithTaskFolderArgs(t *testing.T) {
	root := t.TempDir()
	b := &TaskBoard{deps: TaskBoardDeps{FilesDir: root}}
	dir := filepath.Join(root, "t1")
	pa := PrepareArgs{AddDirs: []string{"/w"}}
	if err := b.withTaskFolderArgs(&pa, "t1"); err != nil {
		t.Fatal(err)
	}
	if len(pa.AddDirs) != 2 || pa.AddDirs[1] != dir {
		t.Fatalf("add dirs %v", pa.AddDirs)
	}
	if st, err := os.Stat(filepath.Join(dir, "handovers")); err != nil || !st.IsDir() {
		t.Fatalf("handovers folder not created: %v", err)
	}
	if len(pa.DisallowedTools) != 0 {
		t.Fatalf("Kira added denies %v", pa.DisallowedTools)
	}
	none := &TaskBoard{}
	pb := PrepareArgs{}
	if err := none.withTaskFolderArgs(&pb, "t1"); err != nil || len(pb.AddDirs) != 0 {
		t.Fatalf("no root granted %v %v", pb.AddDirs, err)
	}
}

// Restarts count inside the window only; older ones age out.
func TestRestartWindow(t *testing.T) {
	now := time.Unix(1_700_000_000, 0)
	b := &TaskBoard{deps: TaskBoardDeps{Now: func() time.Time { return now }}}
	for i := 1; i <= 3; i++ {
		if n := b.bumpRestarts("t"); n != i {
			t.Fatalf("restart %d counted %d", i, n)
		}
	}
	now = now.Add(restartWindow + time.Second)
	if n := b.bumpRestarts("t"); n != 1 {
		t.Fatalf("restart after the window counted %d, want 1", n)
	}
}
