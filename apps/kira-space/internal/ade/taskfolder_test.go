package ade

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/harness"
)

func TestWithTaskFolder(t *testing.T) {
	root := t.TempDir()
	b := &TaskBoard{deps: TaskBoardDeps{FilesDir: root}}
	dir := filepath.Join(root, "t1")
	spec, err := b.withTaskFolder(harness.HeadlessSpec{AddDirs: []string{"/w"}, DisallowedTools: []string{"Bash"}}, "t1")
	if err != nil {
		t.Fatal(err)
	}
	if st, err := os.Stat(dir); err != nil || !st.IsDir() {
		t.Fatalf("folder not created: %v", err)
	}
	if len(spec.AddDirs) != 2 || spec.AddDirs[1] != dir {
		t.Fatalf("add dirs %v", spec.AddDirs)
	}
	if got := spec.AllowedTools; len(got) != 2 || got[0] != "Edit(/"+dir+"/**)" || got[1] != "Write(/"+dir+"/**)" {
		t.Fatalf("allows %v, want Edit and Write on the task folder", got)
	}
	if st, err := os.Stat(filepath.Join(dir, "handovers")); err != nil || !st.IsDir() {
		t.Fatalf("handovers folder not created: %v", err)
	}
	want := append([]string{"Bash"}, harness.GitBookkeepingDenies()...)
	for _, f := range []string{"README.md", "task.yaml", "state.yaml"} {
		want = append(want, "Edit(/"+dir+"/"+f+")", "Write(/"+dir+"/"+f+")")
	}
	if len(spec.DisallowedTools) != len(want) {
		t.Fatalf("denies %v", spec.DisallowedTools)
	}
	for i := range want {
		if spec.DisallowedTools[i] != want[i] {
			t.Fatalf("deny %d = %q, want %q", i, spec.DisallowedTools[i], want[i])
		}
	}
	pa := PrepareArgs{AddDirs: []string{dir}}
	if err := b.withTaskFolderArgs(&pa, "t1"); err != nil || len(pa.AddDirs) != 1 || len(pa.DisallowedTools) != 6+len(harness.GitBookkeepingDenies()) {
		t.Fatalf("args %+v %v", pa, err)
	}
	none := &TaskBoard{}
	if s, err := none.withTaskFolder(harness.HeadlessSpec{}, "t1"); err != nil || len(s.AddDirs) != 0 {
		t.Fatalf("no root granted %v %v", s.AddDirs, err)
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
	if n := b.restartCount("t"); n != 0 {
		t.Fatalf("count after the window = %d, want 0", n)
	}
	if n := b.bumpRestarts("t"); n != 1 {
		t.Fatalf("restart after the window counted %d, want 1", n)
	}
}
