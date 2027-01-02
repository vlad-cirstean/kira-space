// Package config resolves this app's on-disk locations and dev/packaged mode; path logic is
// internal/kirapaths, this file adds the database file name (kira.db).
package config

import (
	"github.com/kirathecat/kira-studio/internal/kirapaths"
)

// KiraSpaceHome is this app's data directory, honouring KIRA_SPACE_HOME.
func KiraSpaceHome() string {
	return kirapaths.SpaceHome()
}

// LogsDirAt is LogsDir against an explicit home dir — see DbPathAt.
func LogsDirAt(home string) string {
	return kirapaths.LogsDirAt(home)
}
