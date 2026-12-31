package flowharness

import (
	"database/sql"
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
)

// runnerVersion names the flow app's daemon dir under <Root>/runner.
const runnerVersion = "flow"

// WithRunner runs agent terminals on a real kira-runner daemon, built once per test process. The
// daemon outlives Restart and Quit like it outlives the desktop; it is killed when the test ends.
func WithRunner() Opt { return func(o *options) { o.runner = true } }

func (a *App) runnerOptions() *appwire.RunnerOptions {
	if a.runnerSrc == "" {
		return nil
	}
	o := &appwire.RunnerOptions{Source: a.runnerSrc, Home: filepath.Join(a.Root, "runner"), Version: a.runnerVersion()}
	if s := a.hostStandIn; s != nil {
		o.HostBackend, o.HostWorkRoot, o.HostRunner = s, s.Work(), s.Runner()
	}
	return o
}

// runnerVersion is the daemon version the next boot starts; Update changes it.
func (a *App) runnerVersion() string {
	if a.runnerVer == "" {
		return runnerVersion
	}
	return a.runnerVer
}

// RunnerDir is the state dir of the flow app's current daemon.
func (a *App) RunnerDir() string { return a.RunnerDirOf(a.runnerVersion()) }

// RunnerDirOf is the state dir of the daemon of one version.
func (a *App) RunnerDirOf(ver string) string { return filepath.Join(a.Root, "runner", ver) }

// Update simulates an app update: the app quits and boots again on runner version ver. The old
// version's daemon keeps running with its sessions, as it does when the installer swaps the bundle.
// Both versions run the same binary: the desktop side of the update is what the tests cover.
func (a *App) Update(t testing.TB, ver string) { a.UpdateAfter(t, ver, nil) }

// UpdateAfter is Update running between on the reopened database before anything boots on it.
func (a *App) UpdateAfter(t testing.TB, ver string, between func(*sql.DB)) {
	t.Helper()
	a.runnerVer = ver
	a.RestartAfter(between)
}

// stopRunner kills every daemon under <Root>/runner; their sessions hang up with them.
func (a *App) stopRunner() {
	dirs, _ := os.ReadDir(filepath.Join(a.Root, "runner"))
	for _, d := range dirs {
		if d.IsDir() {
			rig.KillDaemon(filepath.Join(a.Root, "runner", d.Name()))
		}
	}
	if a.hostStandIn != nil {
		rig.KillDaemon(a.hostStandIn.State())
	}
}
