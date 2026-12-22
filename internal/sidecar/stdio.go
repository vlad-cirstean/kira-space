//go:build unix

package sidecar

import (
	"fmt"
	"os"

	"golang.org/x/sys/unix"
)

// ReserveStdio keeps the real stdin and stdout for frames, on descriptors no child inherits, and
// points fd 0 at /dev/null and fd 1 at stderr: a stray write or child can then neither corrupt the
// stream nor hold the pipe open. Call it before anything else writes.
func ReserveStdio() (in, out *os.File, err error) {
	inFD, err := unix.FcntlInt(os.Stdin.Fd(), unix.F_DUPFD_CLOEXEC, 3)
	if err != nil {
		return nil, nil, fmt.Errorf("sidecar: keep stdin: %w", err)
	}
	outFD, err := unix.FcntlInt(os.Stdout.Fd(), unix.F_DUPFD_CLOEXEC, 3)
	if err != nil {
		return nil, nil, fmt.Errorf("sidecar: keep stdout: %w", err)
	}
	null, err := unix.Open(os.DevNull, unix.O_RDONLY|unix.O_CLOEXEC, 0)
	if err != nil {
		return nil, nil, fmt.Errorf("sidecar: %w", err)
	}
	defer func() { _ = unix.Close(null) }()
	if err := unix.Dup2(null, 0); err != nil {
		return nil, nil, fmt.Errorf("sidecar: replace stdin: %w", err)
	}
	if err := unix.Dup2(2, 1); err != nil {
		return nil, nil, fmt.Errorf("sidecar: replace stdout: %w", err)
	}
	os.Stdout = os.Stderr
	return os.NewFile(uintptr(inFD), "frames-in"), os.NewFile(uintptr(outFD), "frames-out"), nil
}
