//go:build linux || darwin

// Package ptyfile keeps a PTY master non-blocking, so closing it ends a blocked read.
package ptyfile

import (
	"os"
	"syscall"
	"unsafe"

	"github.com/creack/pty"
)

// Pollable re-wraps the master as a non-blocking, poller-registered file: creack/pty's f.Fd()
// forces blocking mode, so a blocked read(2) would outlive Close. It closes ptmx, also on error.
func Pollable(ptmx *os.File) (*os.File, error) {
	fd, err := syscall.Dup(int(ptmx.Fd()))
	_ = ptmx.Close()
	if err != nil {
		return nil, err
	}
	syscall.CloseOnExec(fd)
	if err := syscall.SetNonblock(fd, true); err != nil {
		_ = syscall.Close(fd)
		return nil, err
	}
	return os.NewFile(uintptr(fd), "/dev/ptmx"), nil
}

// SetSize issues TIOCSWINSZ through SyscallConn so the file stays non-blocking (pty.Setsize
// would call Fd()).
func SetSize(ptmx *os.File, ws *pty.Winsize) error {
	rc, err := ptmx.SyscallConn()
	if err != nil {
		return err
	}
	var errno syscall.Errno
	if err := rc.Control(func(fd uintptr) {
		_, _, errno = syscall.Syscall(syscall.SYS_IOCTL, fd, syscall.TIOCSWINSZ, uintptr(unsafe.Pointer(ws)))
	}); err != nil {
		return err
	}
	if errno != 0 {
		return errno
	}
	return nil
}
