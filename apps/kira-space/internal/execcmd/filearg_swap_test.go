package execcmd

import (
	"os"
	"path/filepath"
	"testing"
)

func renderFor(t *testing.T, root, cmd string) Result {
	t.Helper()
	s, err := Parse(cmd, root)
	if err != nil {
		t.Fatal(err)
	}
	argv := s.Stages[0][0].Argv
	e, ok := Lookup(argv[0])
	if !ok {
		t.Fatalf("no entry for %s", argv[0])
	}
	res, err := e.Render(argv, RenderCtx{Worktree: root})
	if err != nil {
		t.Fatalf("%s: %v", cmd, err)
	}
	if len(res.Files) == 0 {
		t.Fatalf("%s pinned no path", cmd)
	}
	return res
}

// Paths the CLI opens at spawn are pinned at render; a swap during the approval wait is refused.
func TestVerifyFilesRefusesSwaps(t *testing.T) {
	cases := []struct {
		name, cmd, path string // path is a regular file unless dir
		dir             bool
	}{
		{"gh body file", "gh pr comment 12 -R github.com/o/r --body-file notes.md", "notes.md", false},
		{"kubectl manifest", "kubectl --context c apply -f m.yaml", "m.yaml", false},
		{"docker bind source", "docker --context c run -v ./m:/h alpine true", "m", true},
		{"docker build context", "docker --context c build ./ctx", "ctx", true},
	}
	for _, tc := range cases {
		t.Run(tc.name+" symlink", func(t *testing.T) {
			root, outside := t.TempDir(), t.TempDir()
			p := filepath.Join(root, tc.path)
			if tc.dir {
				mustMkdir(t, p)
			} else if err := os.WriteFile(p, []byte("kind: ConfigMap\n"), 0o644); err != nil {
				t.Fatal(err)
			}
			res := renderFor(t, root, tc.cmd)
			if err := VerifyFiles(root, res.Files); err != nil {
				t.Fatalf("unchanged path refused: %v", err)
			}
			if err := os.RemoveAll(p); err != nil {
				t.Fatal(err)
			}
			if err := os.Symlink(outside, p); err != nil {
				t.Fatal(err)
			}
			if err := VerifyFiles(root, res.Files); err == nil {
				t.Fatal("swapped symlink accepted")
			}
		})
	}
	t.Run("content swap", func(t *testing.T) {
		root := t.TempDir()
		p := filepath.Join(root, "m.yaml")
		if err := os.WriteFile(p, []byte("kind: ConfigMap\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		res := renderFor(t, root, "kubectl --context c apply -f m.yaml")
		if err := os.WriteFile(p, []byte("kind: DaemonSet\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		if err := VerifyFiles(root, res.Files); err == nil {
			t.Fatal("changed manifest accepted")
		}
	})
}

func mustMkdir(t *testing.T, p string) {
	t.Helper()
	if err := os.MkdirAll(p, 0o755); err != nil {
		t.Fatal(err)
	}
}
