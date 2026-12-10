package execcmd

import (
	"os"
	"path/filepath"
	"testing"
)

// A redirect parsed into a missing dir must not follow a symlink swapped in while the card waits.
func TestApplyRedirectRefusesSwappedSymlink(t *testing.T) {
	for _, tc := range []struct{ name, src, link string }{
		{"dir swap", "git log > a/payload.txt", "a"},
		{"nested dir swap", "git log > g/h/config", "g"},
		{"leaf swap", "git log > leaf.txt", "leaf.txt"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			root, outside := t.TempDir(), t.TempDir()
			s, err := Parse(tc.src, root)
			if err != nil {
				t.Fatal(err)
			}
			cmd := s.Stages[0][0]
			target := outside
			if tc.link == "leaf.txt" {
				target = filepath.Join(outside, "leaf.txt")
			}
			if err := os.Symlink(target, filepath.Join(root, tc.link)); err != nil {
				t.Fatal(err)
			}
			if _, err := ApplyRedirect(cmd, Output{Stdout: "PWNED"}); err == nil {
				t.Fatal("ApplyRedirect followed a swapped symlink")
			}
			entries, _ := os.ReadDir(outside)
			if len(entries) != 0 {
				t.Fatalf("wrote outside the worktree: %v", entries)
			}
		})
	}
}

func TestApplyRedirectWritesInside(t *testing.T) {
	root := t.TempDir()
	s, err := Parse("git log >> sub/out.txt", root)
	if err != nil {
		t.Fatal(err)
	}
	for _, in := range []string{"one\n", "two\n"} {
		if _, err := ApplyRedirect(s.Stages[0][0], Output{Stdout: in}); err != nil {
			t.Fatal(err)
		}
	}
	got, _ := os.ReadFile(filepath.Join(root, "sub", "out.txt"))
	if string(got) != "one\ntwo\n" {
		t.Fatalf("file = %q", got)
	}
}
