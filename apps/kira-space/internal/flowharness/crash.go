package flowharness

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"

// Snapshot is a byte copy of the app home at one moment.
type Snapshot = rig.Snapshot

// Snapshot copies the app home while the app runs.
func (a *App) Snapshot() *Snapshot {
	a.t.Helper()
	return rig.TakeSnapshot(a.t, a.SpaceHome)
}

// CrashTo restores s as a SIGKILL leaves it: later writes are lost and SQLite recovers from the
// main file plus WAL.
func (a *App) CrashTo(s *Snapshot) {
	a.t.Helper()
	a.Quit(a.t)
	s.Restore(a.t, a.SpaceHome)
	a.build()
}
