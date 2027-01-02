package logging

import (
	"os"
	"path/filepath"
	"strings"
	"time"
)

// LogRetentionDays is a fixed 30, not advanced.opLogRetentionDays, which a user may set low to keep
// the op log small.
const LogRetentionDays = 30

// SweepNamed removes the old files of InitNamed. Best-effort: a logs directory or file failure
// never blocks startup.
func SweepNamed(dir, prefix string) {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return
	}
	cutoff := time.Now().Add(-LogRetentionDays * 24 * time.Hour)
	for _, entry := range entries {
		name := entry.Name()
		if entry.IsDir() || !strings.HasPrefix(name, prefix+"-") || !strings.HasSuffix(name, ".log") {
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
