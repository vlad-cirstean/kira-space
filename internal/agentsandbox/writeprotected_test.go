package agentsandbox

import "testing"

// WriteProtected is the exec layer's view of the git rules the profile emits: the common dir whole,
// and a linked worktree's pointer and link files.
func TestGitLayoutWriteProtected(t *testing.T) {
	main := GitLayout{Worktree: "/w/main", GitDir: "/w/main/.git", CommonDir: "/w/main/.git"}
	linked := GitLayout{Worktree: "/w/wt", GitDir: "/w/main/.git/worktrees/wt", CommonDir: "/w/main/.git"}
	for _, c := range []struct {
		name string
		g    GitLayout
		path string
		want bool
	}{
		{"main config", main, "/w/main/.git/config", true},
		{"main work file", main, "/w/main/src/a.go", false},
		{"main dir lookalike", main, "/w/main/.github/x", false},
		{"linked pointer", linked, "/w/wt/.git", true},
		{"linked gitdir file", linked, "/w/main/.git/worktrees/wt/config.worktree", true},
		{"linked work file", linked, "/w/wt/src/a.go", false},
	} {
		if got := c.g.WriteProtected(c.path); got != c.want {
			t.Errorf("%s: WriteProtected(%s) = %v, want %v", c.name, c.path, got, c.want)
		}
	}
}
