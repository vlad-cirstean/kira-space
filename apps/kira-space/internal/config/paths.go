// Package config resolves this app's on-disk locations and dev/packaged mode; path logic is
// internal/kirapaths, this file adds the database file name (kira.db).
package config

import (
	"os"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/kirapaths"
)

// KiraSpaceHome is this app's data directory, honouring KIRA_SPACE_HOME.
func KiraSpaceHome() string {
	return kirapaths.SpaceHome()
}

// DbPath is the database file kira.db under KiraSpaceHome().
func DbPath() string {
	return DbPathAt(KiraSpaceHome())
}

// DbPathAt is DbPath against an explicit home dir, so tests pass t.TempDir().
func DbPathAt(home string) string {
	return kirapaths.DbPathAt(home, "kira.db")
}

func LogsDir() string {
	return LogsDirAt(KiraSpaceHome())
}

// LogsDirAt is LogsDir against an explicit home dir — see DbPathAt.
func LogsDirAt(home string) string {
	return kirapaths.LogsDirAt(home)
}

// EnsureLayout creates the home and its logs directory at 0700, tightening a loose existing one.
func EnsureLayout() error {
	return EnsureLayoutAt(KiraSpaceHome())
}

// EnsureLayoutAt is EnsureLayout for an explicit home, also creating <home>/config at 0700 for the
// config watcher.
func EnsureLayoutAt(home string) error {
	if err := kirapaths.EnsureLayoutAt(home); err != nil {
		return err
	}
	root := configfs.Root(home)
	if err := os.MkdirAll(root, 0o700); err != nil {
		return err
	}
	return os.Chmod(root, 0o700)
}
