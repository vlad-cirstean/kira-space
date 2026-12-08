package daemon

import "syscall"

// childAttr puts the child in its own session and process group; SIGKILL follows the daemon's
// death, so no agent outlives a crashed runner.
func childAttr(ctty bool) *syscall.SysProcAttr {
	return &syscall.SysProcAttr{Setsid: true, Setctty: ctty, Pdeathsig: syscall.SIGKILL}
}
