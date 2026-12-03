// Package kirapaths holds the app-data-directory logic both apps share; each app's internal/config is a thin wrapper passing
// its env-var and directory name.
package kirapaths

import (
	"os"
	"path/filepath"
)

// Home resolves an app's data directory: envVar if set and non-empty, else $HOME/dirName ("." if the OS cannot resolve a home at all).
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

// DbPathAt is the database file path under an explicit home: the caller resolves home first (via Home), so there is no hidden
// env read and a test avoids t.Setenv's parallel-test panic. fileName is the app's database file name.
func DbPathAt(home, fileName string) string {
	return filepath.Join(home, fileName)
}

// LogsDirAt is the app's logs directory under an explicit home dir.
func LogsDirAt(home string) string {
	return filepath.Join(home, "logs")
}

// EnsureLayoutAt creates home and its logs subdirectory at 0700, tightening an existing loose directory too, not only on first create.
func EnsureLayoutAt(home string) error {
	for _, dir := range []string{home, LogsDirAt(home)} {
		if err := os.MkdirAll(dir, 0o700); err != nil {
			return err
		}
		if err := os.Chmod(dir, 0o700); err != nil {
			return err
		}
	}
	return nil
}
