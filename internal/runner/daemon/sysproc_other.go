//go:build !linux

package daemon

import "syscall"

// childAttr puts the child in its own session and process group. This platform has no parent-death
// signal; NewManager kills leftover groups on the next start instead.
func childAttr(ctty bool) *syscall.SysProcAttr {
	return &syscall.SysProcAttr{Setsid: true, Setctty: ctty}
}
