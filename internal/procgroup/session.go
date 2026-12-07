package procgroup

import (
	"context"
	"errors"
	"io"
	"os/exec"
	"syscall"
	"time"
)

// Opts configures RunSession.
type Opts struct {
	Dir            string
	Env            []string
	Stdin          io.Reader
	Stdout, Stderr io.Writer
	Timeout        time.Duration                           // > 0, else error
	Grace          time.Duration                           // SIGTERM to SIGKILL, and cmd.WaitDelay
	Kill           func(pid int, sig syscall.Signal) error // nil: Kill
	// OnStart runs once the process started; done (may be nil) runs after Wait, the escalation stop
	// and the group SIGKILL a timeout or cancel sends.
	OnStart func(pid int) (done func())
}

// Exit is how a run ended.
type Exit struct {
	Code      int
	TimedOut  bool
	Cancelled bool
	// Incomplete means the process exited but a group member held stdout or stderr past Grace
	// (exec.ErrWaitDelay), so output may be missing.
	Incomplete bool
}

// RunSession runs argv in its own session until exit, timeout or ctx end. The error is a start
// failure or a wait error that is neither an exit, WaitDelay, nor its own timeout or cancel.
func RunSession(ctx context.Context, argv []string, o Opts) (Exit, error) {
	if o.Timeout <= 0 {
		return Exit{}, errors.New("procgroup: Opts.Timeout must be positive")
	}
	kill := o.Kill
	if kill == nil {
		kill = Kill
	}
	runCtx, cancel := context.WithTimeout(ctx, o.Timeout)
	defer cancel()

	cmd := exec.CommandContext(runCtx, argv[0], argv[1:]...)
	cmd.Dir, cmd.Env = o.Dir, o.Env
	cmd.Stdin, cmd.Stdout, cmd.Stderr = o.Stdin, o.Stdout, o.Stderr
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	// stopEscalate runs after cmd.Wait returns: a late SIGKILL could hit a group that reused the
	// pid. No lock: Wait blocks until Cancel finishes.
	stopEscalate := GracefulCancel(cmd, o.Grace, kill)

	if err := cmd.Start(); err != nil {
		return Exit{}, err
	}
	var done func()
	if o.OnStart != nil {
		done = o.OnStart(cmd.Process.Pid)
	}
	waitErr := cmd.Wait()
	stopEscalate()

	timedOut := errors.Is(runCtx.Err(), context.DeadlineExceeded) && ctx.Err() == nil
	cancelled := !timedOut && ctx.Err() != nil
	if timedOut || cancelled {
		// Wait returning means only the shell exited: another group member ignoring SIGTERM may
		// outlive the hard timeout, as stopEscalate cancelled its killer.
		_ = kill(cmd.Process.Pid, syscall.SIGKILL)
	}
	if done != nil {
		done()
	}

	exit := Exit{TimedOut: timedOut, Cancelled: cancelled}
	if waitErr == nil {
		return exit, nil
	}
	var exitErr *exec.ExitError
	hasExitErr := errors.As(waitErr, &exitErr)
	if hasExitErr {
		exit.Code = exitErr.ExitCode()
	}
	if errors.Is(waitErr, exec.ErrWaitDelay) {
		// A script can exit successfully while a background child holds stdout open: WaitDelay
		// stops waiting, so take the exit code from ProcessState and mark the output incomplete.
		if !hasExitErr && cmd.ProcessState != nil {
			exit.Code = cmd.ProcessState.ExitCode()
		}
		exit.Incomplete = true
		return exit, nil
	}
	if hasExitErr || timedOut || cancelled {
		// A kill by our own cancellation or timeout makes Wait return "signal: killed"; TimedOut
		// and Cancelled say why.
		return exit, nil
	}
	return Exit{}, waitErr
}
