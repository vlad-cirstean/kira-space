package githostflow_test

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func ghTool(t *testing.T, app *flowharness.App) bridge.Tool {
	t.Helper()
	res, err := app.W.GitHost.Tools(ctx, bridge.ToolsArgs{Refresh: true})
	if err != nil {
		t.Fatalf("Tools: %v", err)
	}
	for _, tool := range res.Tools {
		if tool.Provider == "github" {
			return tool
		}
	}
	t.Fatalf("no github tool in %+v", res.Tools)
	return bridge.Tool{}
}

func writeGhFile(t *testing.T, app *flowharness.App, name, body string) string {
	t.Helper()
	p := filepath.Join(app.FakeDir, name)
	if err := os.WriteFile(p, []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
	return p
}

// readPids returns the fake gh's own pid and its forked child's (0 when none).
func readPids(t *testing.T, path string) (int, int) {
	t.Helper()
	var raw []byte
	testx.WaitUntil(t, 5*time.Second, func() bool {
		var err error
		raw, err = os.ReadFile(path)
		return err == nil && strings.Contains(string(raw), "\n")
	})
	parts := strings.Fields(string(raw))
	own, err1 := strconv.Atoi(parts[0])
	child, err2 := strconv.Atoi(parts[1])
	if err1 != nil || err2 != nil {
		t.Fatalf("pid file %q", raw)
	}
	return own, child
}

func gone(p int) bool { return syscall.Kill(p, 0) == syscall.ESRCH }

func killOnCleanup(t *testing.T, child int) {
	t.Cleanup(func() {
		if child > 0 {
			_ = syscall.Kill(child, syscall.SIGKILL)
		}
	})
}

// A probe that hits its deadline must not leave a SIGTERM-ignoring group member behind.
func TestGhProbeTimeoutKillsGroup(t *testing.T) {
	app := flowharness.New(t)
	pids := filepath.Join(app.Work, "version.pids")
	app.Scenario(fakeagent.Scenario{Gh: []fakeagent.GhRule{
		{Match: "--version", SpawnChild: true, ChildIgnoresTerm: true, Hang: true, PidFile: pids},
	}})
	gh := ghTool(t, app)
	own, child := readPids(t, pids)
	killOnCleanup(t, child)
	// 5 s is github's unexported versionProbeTimeout.
	if want := cliprobe.TimeoutReason("gh --version", 5*time.Second); gh.Status.Kind != "notFound" || gh.Status.Reason != want {
		t.Fatalf("gh status = %+v, want notFound %q", gh.Status, want)
	}
	testx.WaitUntil(t, 8*time.Second, func() bool { return gone(own) && gone(child) && gone(-own) })
}

// gh exits 0 but a forked process keeps its stdout open: the probe still reads the version.
func TestGhProbeSurvivesHeldPipe(t *testing.T) {
	app := flowharness.New(t)
	pids := filepath.Join(app.Work, "version.pids")
	app.Scenario(fakeagent.Scenario{Gh: []fakeagent.GhRule{
		{Match: "--version", Emit: writeGhFile(t, app, "gh-version.txt", "gh version 2.42.0 (2024-01-08)\n"), SpawnChild: true, ChildHoldsStdout: true, PidFile: pids},
		{Match: "auth status", Emit: writeGhFile(t, app, "gh-auth.txt", "github.com\n  Logged in to github.com account octocat (keyring)\n")},
	}})
	gh := ghTool(t, app)
	_, child := readPids(t, pids)
	killOnCleanup(t, child)
	if gh.Status.Kind != "ok" || gh.Status.Version != "2.42.0" || gh.Status.Account != "octocat" {
		t.Fatalf("gh status = %+v", gh.Status)
	}
}
