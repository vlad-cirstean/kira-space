package wireapp

import (
	"database/sql"
	"path/filepath"
	"testing"
)

// RunnerDir is the state dir of the current daemon of WithRunner.
func (a *App) RunnerDir() string { return a.RunnerDirOf(a.doc.Runner.Version) }

// RunnerDirOf is the state dir of the daemon of one version.
func (a *App) RunnerDirOf(version string) string { return filepath.Join(a.Root, "runner", version) }

// Update simulates an app update: the app quits and boots again on runner version. The old
// version's daemon keeps running with its sessions, as it does when the installer swaps the
// bundle. Both versions run the same binary.
func (a *App) Update(t testing.TB, version string) {
	t.Helper()
	a.UpdateAfter(t, version, nil)
}

// UpdateAfter is Update running between on the closed database before anything boots on it.
func (a *App) UpdateAfter(t testing.TB, version string, between func(*sql.DB)) {
	t.Helper()
	if a.doc.Runner.Source == "" {
		t.Fatal("wireapp: Update needs WithRunner")
	}
	a.RestartAfter(func(db *sql.DB) {
		// The next start reads the document; the quit before it still ran the old version.
		a.doc.Runner.Version = version
		if between != nil {
			between(db)
		}
	})
}
