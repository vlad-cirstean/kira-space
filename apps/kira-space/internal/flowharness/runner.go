package flowharness

import (
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"sync"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
)

// runnerVersion names the flow app's daemon dir under <Root>/runner.
const runnerVersion = "flow"

var (
	runnerOnce sync.Once
	runnerDir  string // holds the one kira-runner build of this test process
	runnerBin  string
	runnerErr  error
)

// WithRunner runs agent terminals on a real kira-runner daemon, built once per test process. The
// daemon outlives Restart and Quit like it outlives the desktop; it is killed when the test ends.
func WithRunner() Opt { return func(o *options) { o.runner = true } }

// buildRunner compiles the runner; New calls it before it rewrites HOME, so the build cache holds.
func buildRunner(t testing.TB) string {
	t.Helper()
	runnerOnce.Do(func() {
		runnerDir, runnerErr = os.MkdirTemp("", "ksf-runner")
		if runnerErr != nil {
			return
		}
		runnerBin = filepath.Join(runnerDir, "kira-runner")
		cmd := exec.Command("go", "build", "-o", runnerBin, "github.com/kirathecat/kira-studio/apps/kira-space/cmd/kira-runner")
		cmd.Env = append(os.Environ(), "CGO_ENABLED=0")
		if b, err := cmd.CombinedOutput(); err != nil {
			runnerErr = &buildError{err: err, out: string(b)}
		}
	})
	if runnerErr != nil {
		t.Fatalf("build kira-runner: %v", runnerErr)
	}
	return runnerBin
}

type buildError struct {
	err error
	out string
}

func (e *buildError) Error() string { return e.err.Error() + "\n" + e.out }

func removeRunnerBuild() {
	if runnerDir != "" {
		_ = os.RemoveAll(runnerDir)
	}
}

func (a *App) runnerOptions() *appwire.RunnerOptions {
	if a.runnerSrc == "" {
		return nil
	}
	return &appwire.RunnerOptions{Source: a.runnerSrc, Home: filepath.Join(a.Root, "runner"), Version: runnerVersion}
}

// RunnerDir is the state dir of the flow app's daemon.
func (a *App) RunnerDir() string { return filepath.Join(a.Root, "runner", runnerVersion) }

// stopRunner kills the flow app's daemon; its sessions hang up with it.
func (a *App) stopRunner() {
	raw, err := os.ReadFile(filepath.Join(a.Root, "runner", runnerVersion, "state.json"))
	if err != nil {
		return
	}
	var doc struct {
		Pid int `json:"pid"`
	}
	if json.Unmarshal(raw, &doc) == nil && doc.Pid > 0 {
		_ = syscall.Kill(doc.Pid, syscall.SIGKILL)
	}
}
