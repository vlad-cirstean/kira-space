package config

import (
	"os"

	"github.com/kirathecat/kira-studio/internal/filelock"
)

// AcquireLock takes an exclusive non-blocking flock on path; ok=false with a nil error means
// another instance holds it; keep the file open.
func AcquireLock(path string) (f *os.File, ok bool, err error) { return filelock.TryLock(path) }
