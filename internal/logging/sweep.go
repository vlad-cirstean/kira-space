package logging

import (
	"os"
	"path/filepath"
	"strings"
	"time"
)

// LogRetentionDays is a fixed 30, not advanced.opLogRetentionDays: that setting is the op log's
// retention, and reusing it would surprise a user who sets it low to keep the op log small.
const LogRetentionDays = 30

// Sweep is best-effort and total: an unreadable or missing logs directory, or a file that fails to
// stat or remove, never blocks startup. dir is an argument for the same repo-root visibility reason
// as Init.
func Sweep(dir string) {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return
	}
	cutoff := time.Now().Add(-LogRetentionDays * 24 * time.Hour)
	for _, entry := range entries {
		name := entry.Name()
		if entry.IsDir() || !strings.HasPrefix(name, "kira-") || !strings.HasSuffix(name, ".log") {
			continue
		}
		path := filepath.Join(dir, name)
		info, err := entry.Info()
		if err != nil {
			continue
		}
		if info.ModTime().Before(cutoff) {
			_ = os.Remove(path)
		}
	}
}
