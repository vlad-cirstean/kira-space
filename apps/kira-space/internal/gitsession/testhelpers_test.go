package gitsession

import (
	"os"
	"os/exec"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

func runGitStack(t *testing.T, dir string, args ...string) {
	t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(),
		"GIT_AUTHOR_NAME=Test", "GIT_AUTHOR_EMAIL=test@example.com",
		"GIT_COMMITTER_NAME=Test", "GIT_COMMITTER_EMAIL=test@example.com",
	)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
}

func writeFileStack(t *testing.T, dir, name, content string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(dir, name), []byte(content), 0o644); err != nil {
		t.Fatalf("write %s: %v", name, err)
	}
}

func newStackTestEntryWithRunner(t *testing.T, runner gitclient.Runner, repoDir string) *RepoEntry {
	t.Helper()
	_, entry := newStackTestConnAndEntry(t, runner, repoDir)
	return entry
}

func newStackTestConnAndEntry(t *testing.T, runner gitclient.Runner, repoDir string) (*Conn, *RepoEntry) {
	t.Helper()
	return newTestEntry(t, ConnID("stack-test-conn"), repoDir, testEntryOpts{runner: runner})
}
