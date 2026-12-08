//go:build linux || darwin

package terminal

import (
	"context"
	"time"

	"github.com/shirou/gopsutil/v4/process"
	"golang.org/x/sys/unix"
)

const cwdTimeout = 2 * time.Second

// Cwd is the pty foreground group's working directory, else the shell's, else the start cwd: a
// running tool prints paths relative to its own.
func (b *ptyBackend) Cwd() string {
	ctx, cancel := context.WithTimeout(context.Background(), cwdTimeout)
	defer cancel()
	if pgid := b.foregroundPgid(); pgid > 0 {
		if dir := processCwd(ctx, pgid); dir != "" {
			return dir
		}
	}
	if b.cmd != nil && b.cmd.Process != nil {
		if dir := processCwd(ctx, int32(b.cmd.Process.Pid)); dir != "" {
			return dir
		}
	}
	return b.cwd
}

// foregroundPgid reads TIOCGPGRP through SyscallConn; ptmx.Fd() would force blocking mode.
func (b *ptyBackend) foregroundPgid() int32 {
	rc, err := b.ptmx.SyscallConn()
	if err != nil {
		return 0
	}
	var pgid int
	var ioErr error
	if err := rc.Control(func(fd uintptr) {
		pgid, ioErr = unix.IoctlGetInt(int(fd), unix.TIOCGPGRP)
	}); err != nil || ioErr != nil {
		return 0
	}
	return int32(pgid)
}

func processCwd(ctx context.Context, pid int32) string {
	p, err := process.NewProcessWithContext(ctx, pid)
	if err != nil {
		return ""
	}
	dir, err := p.CwdWithContext(ctx)
	if err != nil {
		return ""
	}
	return dir
}
