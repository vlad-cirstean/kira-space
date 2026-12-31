// Package filelock is the one exclusive, non-blocking advisory file lock of the repo.
package filelock

import (
	"errors"
	"io/fs"
	"os"
	"syscall"
)

// TryLock takes an exclusive non-blocking flock on path. ok=false with nil error means another
// holder has it: supported, not a failure.
func TryLock(path string) (f *os.File, ok bool, err error) {
	file, err := os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		return nil, false, err
	}
	if err := syscall.Flock(int(file.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		_ = file.Close()
		if err == syscall.EWOULDBLOCK {
			return nil, false, nil
		}
		return nil, false, err
	}
	return file, true, nil
}

// Held reports whether another holder has the lock at path. It creates and writes nothing, so a
// missing file is not held.
func Held(path string) (bool, error) {
	file, err := os.Open(path)
	if errors.Is(err, fs.ErrNotExist) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	// Closing drops the lock taken to find out.
	defer func() { _ = file.Close() }()
	err = syscall.Flock(int(file.Fd()), syscall.LOCK_SH|syscall.LOCK_NB)
	if errors.Is(err, syscall.EWOULDBLOCK) {
		return true, nil
	}
	return false, err
}
