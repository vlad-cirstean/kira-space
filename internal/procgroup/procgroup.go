// Every one of those packages spawns via os/exec in its own process group (Setsid or Setpgid) so a
// group signal reaches what the direct child forked (ssh, a credential helper, a hook, a build
// child).
package procgroup

import (
	"errors"
	"os/exec"
	"syscall"
	"time"
)

// Kill signals pid's whole process group — the negative pid targets the group. ESRCH (no such
// process/group — already gone) is not an error: the intended outcome already holds.
func Kill(pid int, sig syscall.Signal) error {
	if err := syscall.Kill(-pid, sig); err != nil && !errors.Is(err, syscall.ESRCH) {
		return err
	}
	return nil
}

// GracefulCancel wires cmd.Cancel and cmd.WaitDelay to SIGTERM at once on cancel, then SIGKILL
// after delay unless the returned stop runs first. kill is a test seam. stop must run only after
// cmd exits: cmd.Wait blocks until a running Cancel goroutine finishes.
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
