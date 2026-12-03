package gitrpc

import (
	"context"
	"os"
	"os/exec"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
)

func smokeGit(t *testing.T, dir string, extraEnv []string, args ...string) {
	t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(),
		"GIT_AUTHOR_NAME=Test", "GIT_AUTHOR_EMAIL=test@example.com",
		"GIT_COMMITTER_NAME=Test", "GIT_COMMITTER_EMAIL=test@example.com",
	)
	cmd.Env = append(cmd.Env, extraEnv...)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
}

type smokeConnOpts struct {
	discovery func(runner gitclient.Runner) *gitclient.Discovery
}

func smokeConn(t *testing.T, connID gitsession.ConnID, dir string, opts smokeConnOpts) (Handlers, string) {
	t.Helper()
	if _, err := exec.LookPath("git"); err != nil {
		t.Skip("git not on PATH")
	}
	runner := gitclient.NewExecRunner()
	registry := gitsession.NewRegistry(runner)
	t.Cleanup(registry.Close)

	deps := Deps{Runner: runner, Registry: registry, ServerVersion: "test"}
	if opts.discovery != nil {
		deps.Discovery = opts.discovery(runner)
	}
	router := New(deps)
	conn := gitsession.NewConn(connID, "test-client", "test-label", nil)
	t.Cleanup(conn.Close)
	handlers := router.ForConn(conn)

	summary, err := conn.Open(context.Background(), registry, "git", dir)
	if err != nil {
		t.Fatalf("conn.Open: %v", err)
	}
	return handlers, summary.RepoID
}

func smokeGitQ(t *testing.T, dir string, args ...string) {
	t.Helper()
	smokeGit(t, dir, nil, args...)
}
