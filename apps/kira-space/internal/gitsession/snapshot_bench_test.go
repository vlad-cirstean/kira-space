package gitsession

import (
	"bytes"
	"context"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

)

func benchGit(b *testing.B, dir, stdin string, args ...string) string {
	b.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "GIT_CONFIG_GLOBAL=/dev/null", "GIT_CONFIG_SYSTEM=/dev/null",
		"GIT_AUTHOR_NAME=b", "GIT_AUTHOR_EMAIL=b@x", "GIT_COMMITTER_NAME=b", "GIT_COMMITTER_EMAIL=b@x")
	if stdin != "" {
		cmd.Stdin = strings.NewReader(stdin)
	}
	var out, errb bytes.Buffer
	cmd.Stdout, cmd.Stderr = &out, &errb
	if err := cmd.Run(); err != nil {
		b.Fatalf("git %v: %v: %s", args, err, errb.String())
	}
	return strings.TrimSpace(out.String())
}

// synthSnapshotRepo builds a repo shaped like a large monorepo clone: 10k local and 10k remote
// refs, 2k branches with an upstream, packed refs, 30 linked worktrees.
func synthSnapshotRepo(b *testing.B) string {
	b.Helper()
	dir := b.TempDir()
	benchGit(b, dir, "", "init", "-q", "-b", "main")
	var fi strings.Builder
	for i := 0; i < 300; i++ {
		fmt.Fprintf(&fi, "commit refs/heads/main\nmark :%d\ncommitter b <b@x> %d +0000\ndata 2\nc\n", i+1, 1700000000+i)
		if i > 0 {
			fmt.Fprintf(&fi, "from :%d\n", i)
		}
		fmt.Fprintf(&fi, "M 644 inline f\ndata 4\n%03d\n\n", i%1000)
	}
	benchGit(b, dir, fi.String(), "fast-import", "--quiet")
	benchGit(b, dir, "", "reset", "-q", "--hard", "main")
	tip := benchGit(b, dir, "", "rev-parse", "HEAD")
	var up strings.Builder
	var cfg strings.Builder
	for i := 0; i < 10000; i++ {
		fmt.Fprintf(&up, "create refs/heads/feat/b%d %s\ncreate refs/remotes/origin/feat/b%d %s\n", i, tip, i, tip)
		if i < 2000 {
			fmt.Fprintf(&cfg, "[branch \"feat/b%d\"]\n\tremote = origin\n\tmerge = refs/heads/feat/b%d\n", i, i)
		}
	}
	benchGit(b, dir, up.String(), "update-ref", "--stdin")
	f, err := os.OpenFile(filepath.Join(dir, ".git", "config"), os.O_APPEND|os.O_WRONLY, 0o644)
	if err != nil {
		b.Fatal(err)
	}
	if _, err := f.WriteString("[remote \"origin\"]\n\turl = /nonexistent\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n" + cfg.String()); err != nil {
		b.Fatal(err)
	}
	f.Close()
	benchGit(b, dir, "", "pack-refs", "--all")
	for i := 0; i < 30; i++ {
		benchGit(b, dir, "", "worktree", "add", "-q", "-b", fmt.Sprintf("wt/%d", i), filepath.Join(b.TempDir(), "wt"), "main")
	}
	return dir
}

// BenchmarkPassiveSnapshot is report-only: the cost of one passive reconcile read on a large repo
// (BranchInventory vs the lean for-each-ref plus worktree list). KIRA_BENCH_REPO=<path> runs the
// same reads on a real repo; without it a synthetic one is built.
func BenchmarkPassiveSnapshot(b *testing.B) {
	dir := os.Getenv("KIRA_BENCH_REPO")
	if dir == "" {
		dir = synthSnapshotRepo(b)
	}
	_, entry := newTestEntry(b, "bench", dir, testEntryOpts{})
	ctx := context.Background()
	lean := []string{
		"for-each-ref", "--format=%(refname)%00%(objectname)%00%(worktreepath)%00%(upstream)%00",
		"--exclude=refs/remotes/*/HEAD", "refs/heads", "refs/remotes",
	}
	b.Run("inventory", func(b *testing.B) {
		for i := 0; i < b.N; i++ {
			if _, err := entry.BranchInventory(ctx); err != nil {
				b.Fatal(err)
			}
		}
	})
	b.Run("lean", func(b *testing.B) {
		for i := 0; i < b.N; i++ {
			if _, err := entry.runOne(ctx, lean); err != nil {
				b.Fatal(err)
			}
			if _, err := entry.rawWorktreeList(ctx); err != nil {
				b.Fatal(err)
			}
		}
	})
	b.Run("worktrees", func(b *testing.B) {
		for i := 0; i < b.N; i++ {
			if _, err := entry.rawWorktreeList(ctx); err != nil {
				b.Fatal(err)
			}
		}
	})
}
