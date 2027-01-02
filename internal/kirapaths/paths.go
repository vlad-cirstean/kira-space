// Package kirapaths holds the app-data-directory logic both apps share; each app's internal/config
// is a thin wrapper passing its env-var and directory name.
package kirapaths

import (
	"os"
	"path/filepath"
)

// Home resolves an app's data directory: envVar if set and non-empty, else $HOME/dirName ("." if
// the OS cannot resolve a home at all).
func Home(envVar, dirName string) string {
	if home := os.Getenv(envVar); home != "" {
		return home
	}
	requireTestHome(envVar)
	dir, err := os.UserHomeDir()
	if err != nil {
		dir = "."
	}
	return filepath.Join(dir, dirName)
}

// SpaceHome is the Kira Space data directory: $KIRA_SPACE_HOME, else ~/.kira-space.
func SpaceHome() string {
	return Home("KIRA_SPACE_HOME", ".kira-space")
}

func LogsDirAt(home string) string {
	return filepath.Join(home, "logs")
}
