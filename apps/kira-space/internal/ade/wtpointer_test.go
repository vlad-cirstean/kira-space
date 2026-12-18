package ade

import (
	"os"
	"path/filepath"
	"testing"
)

func TestWorktreePointerSound(t *testing.T) {
	root, err := filepath.EvalSymlinks(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	common := filepath.Join(root, "repo", ".git")
	admin := filepath.Join(common, "worktrees", "feat")
	evil := filepath.Join(root, "evil")
	for _, d := range []string{admin, evil, filepath.Join(root, "wt"), filepath.Join(common, "worktrees", "nested", "deep")} {
		if err := os.MkdirAll(d, 0o755); err != nil {
			t.Fatal(err)
		}
	}
	if err := os.Symlink(evil, filepath.Join(common, "worktrees", "link")); err != nil {
		t.Fatal(err)
	}
	pointer := func(name, content string, symlinkTo string) string {
		wt := filepath.Join(root, name)
		if err := os.MkdirAll(wt, 0o755); err != nil {
			t.Fatal(err)
		}
		dot := filepath.Join(wt, ".git")
		if symlinkTo != "" {
			if err := os.Symlink(symlinkTo, dot); err != nil {
				t.Fatal(err)
			}
		} else if err := os.WriteFile(dot, []byte(content), 0o644); err != nil {
			t.Fatal(err)
		}
		return wt
	}
	real := pointer("ok", "gitdir: "+admin+"\n", "")
	for name, c := range map[string]struct {
		wt   string
		want bool
	}{
		"git's pointer":    {real, true},
		"outside the repo": {pointer("out", "gitdir: "+evil+"\n", ""), false},
		"symlinked admin":  {pointer("lnk", "gitdir: "+filepath.Join(common, "worktrees", "link")+"\n", ""), false},
		"nested admin":     {pointer("nest", "gitdir: "+filepath.Join(common, "worktrees", "nested", "deep")+"\n", ""), false},
		"pointer symlink":  {pointer("sym", "", filepath.Join(real, ".git")), false},
		"no gitdir line":   {pointer("junk", "hello\n", ""), false},
		"missing pointer":  {filepath.Join(root, "wt"), false},
	} {
		if got := worktreePointerSound(common, c.wt); got != c.want {
			t.Errorf("%s: sound = %v, want %v", name, got, c.want)
		}
	}
}
