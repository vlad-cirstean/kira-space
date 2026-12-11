package ade

import (
	"bytes"
	"context"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"sync/atomic"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// BenchmarkCandidateBranches times the add-branch listing: 1 or 8 wide repos, warm (repeat calls on
// open entries) or cold (fresh entries per call). Report-only: scale probe, not a regression guard.
func BenchmarkCandidateBranches(b *testing.B) {
	for _, repos := range []int{1, 8} {
		dirs := wideRepoCopies(b, repos)
		b.Run(fmt.Sprintf("repos%d/warm", repos), func(b *testing.B) { benchCandidates(b, dirs, true) })
		b.Run(fmt.Sprintf("repos%d/cold", repos), func(b *testing.B) { benchCandidates(b, dirs, false) })
	}
}

func benchCandidates(b *testing.B, dirs []string, warm bool) {
	var spawns atomic.Int64
	var scope *cleanupScope
	open := func() *boardHarness {
		scope = &cleanupScope{TB: b}
		h := newBoardHarnessWith(scope, func(r gitclient.Runner) gitclient.Runner { return spawnCounter{r, &spawns} })
		for i, d := range dirs {
			h.addRepo(fmt.Sprintf("r%d", i), d)
		}
		return h
	}
	defer func() {
		if scope != nil {
			scope.run()
		}
	}()
	ctx := context.Background()
	var h *boardHarness
	if warm {
		h = open()
		if _, err := h.board.CandidateBranches(ctx, ""); err != nil {
			b.Fatal(err)
		}
	}
	var total int64
	b.ResetTimer()
	for range b.N {
		if !warm {
			b.StopTimer()
			h = open()
			b.StartTimer()
		}
		spawns.Store(0)
		res, err := h.board.CandidateBranches(ctx, "")
		if err != nil {
			b.Fatal(err)
		}
		total += spawns.Load()
		if len(res.Branches) == 0 {
			b.Fatal("no candidates")
		}
		if !warm {
			b.StopTimer()
			scope.run() // free the watchers: a cold loop would exhaust inotify instances
			b.StartTimer()
		}
	}
	b.ReportMetric(float64(total)/float64(b.N), "spawns/op")
}

// cleanupScope runs a harness's cleanups when asked, not when the benchmark ends.
type cleanupScope struct {
	testing.TB
	fns []func()
}

func (c *cleanupScope) Cleanup(fn func()) { c.fns = append(c.fns, fn) }

func (c *cleanupScope) run() {
	for i := len(c.fns) - 1; i >= 0; i-- {
		c.fns[i]()
	}
	c.fns = nil
}

// wideRepoCopies builds one wide repo and copies it n-1 times.
func wideRepoCopies(b *testing.B, n int) []string {
	b.Helper()
	first := initWideRepo(b, 20000, 300)
	dirs := []string{first}
	for range n - 1 {
		dst := filepath.Join(b.TempDir(), "repo")
		if out, err := exec.Command("cp", "-a", first, dst).CombinedOutput(); err != nil {
			b.Fatalf("cp: %v\n%s", err, out)
		}
		dirs = append(dirs, dst)
	}
	return dirs
}

// initWideRepo builds, with one `git fast-import`, a repo of `commits` linear commits on main and
// `branches` local branches of 3 commits forked in the last half: half track origin/main, half
// their own remote ref; plus extra remote-only refs, 600 remote refs in all. Commit-graph written.
func initWideRepo(tb testing.TB, commits, branches int) string {
	tb.Helper()
	dir := tb.TempDir()
	runGitQueue(tb, dir, "init", "-q", "-b", "main")
	runGitQueue(tb, dir, "config", "user.name", queueMineName)
	runGitQueue(tb, dir, "config", "user.email", queueMineEmail)
	runGitQueue(tb, dir, "remote", "add", "origin", "https://example.invalid/wide.git")

	const base = 1700000000
	var s bytes.Buffer
	commit := func(ref string, mark, from int, ts int) {
		fmt.Fprintf(&s, "commit %s\nmark :%d\ncommitter %s <%s> %d +0000\ndata 2\nc\n", ref, mark, queueMineName, queueMineEmail, ts)
		if from > 0 {
			fmt.Fprintf(&s, "from :%d\n", from)
		}
		body := fmt.Sprintf("%d\n", mark)
		fmt.Fprintf(&s, "M 100644 inline f.txt\ndata %d\n%s\n", len(body), body)
	}
	for i := 1; i <= commits; i++ {
		commit("refs/heads/main", i, i-1, base+i)
	}
	mark := commits
	remoteTotal := 600
	for k := range branches {
		from := commits/2 + k*(commits/2-4)/branches
		ref := fmt.Sprintf("refs/heads/b%d", k)
		for j := range 3 {
			mark++
			commit(ref, mark, from, base+commits+k*3+j)
			from = mark
		}
		fmt.Fprintf(&s, "reset refs/remotes/origin/b%d\nfrom :%d\n\n", k, mark)
		remoteTotal--
	}
	fmt.Fprintf(&s, "reset refs/remotes/origin/main\nfrom :%d\n\n", commits)
	remoteTotal--
	for k := range remoteTotal {
		fmt.Fprintf(&s, "reset refs/remotes/origin/r%d\nfrom :%d\n\n", k, commits/2+k)
	}
	fi := exec.Command("git", "fast-import", "--quiet")
	fi.Dir = dir
	fi.Stdin = &s
	if out, err := fi.CombinedOutput(); err != nil {
		tb.Fatalf("fast-import: %v\n%s", err, out)
	}
	for k := range branches {
		name := fmt.Sprintf("b%d", k)
		merge := "refs/heads/main"
		if k%2 == 1 {
			merge = "refs/heads/" + name
		}
		runGitQueue(tb, dir, "config", "branch."+name+".remote", "origin")
		runGitQueue(tb, dir, "config", "branch."+name+".merge", merge)
	}
	runGitQueue(tb, dir, "config", "branch.main.remote", "origin")
	runGitQueue(tb, dir, "config", "branch.main.merge", "refs/heads/main")
	runGitQueue(tb, dir, "reset", "-q", "--hard", "main")
	runGitQueue(tb, dir, "commit-graph", "write", "--reachable")
	if _, err := os.Stat(filepath.Join(dir, ".git")); err != nil {
		tb.Fatal(err)
	}
	return dir
}
