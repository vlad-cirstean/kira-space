// Package procgroup spawns via os/exec in its own process group (Setsid or Setpgid) so a group
// signal reaches what the child forked.
package procgroup

import (
	"errors"
	"os/exec"
	"syscall"
	"time"
)

// Kill signals pid's whole process group (the negative pid); ESRCH is not an error, as the intended
// outcome already holds.
func Kill(pid int, sig syscall.Signal) error {
	if err := syscall.Kill(-pid, sig); err != nil && !errors.Is(err, syscall.ESRCH) {
		return err
	}
	return nil
}

// GracefulCancel sends SIGTERM on cancel, then SIGKILL after delay unless stop runs first; stop
// must follow cmd exit (cmd.Wait blocks on a running Cancel).
func GracefulCancel(cmd *exec.Cmd, delay time.Duration, kill func(int, syscall.Signal) error) (stop func()) {
	var escalate *time.Timer
	cmd.Cancel = func() error {
		_ = kill(cmd.Process.Pid, syscall.SIGTERM)
		escalate = time.AfterFunc(delay, func() {
			_ = kill(cmd.Process.Pid, syscall.SIGKILL)
		})
		return nil
	}
	cmd.WaitDelay = delay
	return func() {
		if escalate != nil {
			escalate.Stop()
		}
	}
}
