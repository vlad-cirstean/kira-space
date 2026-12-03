package gitprepare

import (
	"context"
	"errors"
	"os/exec"
	"slices"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/procgroup"
)

const DefaultPrepareTimeout = 15 * time.Minute

// gracefulStopDelay is SIGTERM's grace before SIGKILL; a var so runner_test.go can shorten it.
var gracefulStopDelay = 2 * time.Second

// Spec is one prepare-script invocation; Env is the full child environment, never appended to
// os.Environ().
type Spec struct {
	Shell      string
	LoginShell bool
	Script     string
	Dir        string
	Env        []string
	Timeout    time.Duration
	// OnBatch, when non-nil, receives throttled, capped batches of sanitized output lines before
	// Run returns; it may run on another goroutine.
	OnBatch func([]Line)
	// Wrap is an argv prefix the shell command runs behind, such as a sandbox runner.
	Wrap    []string
	OnStart func(pid int)
}

// Result is Run's outcome; Output is the final capped, sanitized transcript, not the live stream.
type Result struct {
	ExitCode  int
	TimedOut  bool
	Cancelled bool
	Output    []Line
	Truncated bool
	// Incomplete is not Truncated: the script exited successfully but a background process held
	// stdout or stderr past WaitDelay, so the transcript may miss output.
	Incomplete bool
}

type Runner interface {
	Run(ctx context.Context, spec Spec) (Result, error)
}

// NewOSRunner returns the real, os/exec-backed Runner.
func NewOSRunner() Runner { return osRunner{} }

type osRunner struct{}

var killGroup = procgroup.Kill

// Run spawns the script under spec.Dir and spec.Env; Setsid reaches forked children, timeout or ctx
// sends SIGTERM then SIGKILL.
func (osRunner) Run(ctx context.Context, spec Spec) (Result, error) {
	if spec.Timeout <= 0 {
		return Result{}, errors.New("gitprepare: Spec.Timeout must be positive")
	}
	runCtx, cancel := context.WithTimeout(ctx, spec.Timeout)
	defer cancel()

	argv := append(slices.Clone(spec.Wrap), loginshell.BuildArgv(spec.Shell, spec.LoginShell, spec.Script)...)
	cmd := exec.CommandContext(runCtx, argv[0], argv[1:]...)
	cmd.Dir = spec.Dir
	cmd.Env = spec.Env
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	// stopEscalate is stopped after cmd.Wait returns: a late SIGKILL could hit a group that reused
	// the pid. No lock: Wait blocks until Cancel finishes.
	stopEscalate := procgroup.GracefulCancel(cmd, gracefulStopDelay, killGroup)

	collector := newOutputCollector(spec.OnBatch)
	cmd.Stdout = collector.stdoutWriter()
	cmd.Stderr = collector.stderrWriter()

	if err := cmd.Start(); err != nil {
		return Result{}, err
	}
	if spec.OnStart != nil {
		spec.OnStart(cmd.Process.Pid)
	}

	tickerDone := make(chan struct{})
	tickerExited := make(chan struct{})
	ticker := time.NewTicker(batchInterval)
	go func() {
		defer close(tickerExited)
		defer ticker.Stop()
		for {
			select {
			case <-ticker.C:
				collector.tick()
			case <-tickerDone:
				return
			}
		}
	}()

	waitErr := cmd.Wait()
	stopEscalate()
	close(tickerDone)
	<-tickerExited
	collector.flush()

	timedOut := errors.Is(runCtx.Err(), context.DeadlineExceeded) && ctx.Err() == nil
	cancelled := !timedOut && ctx.Err() != nil

	if (timedOut || cancelled) && cmd.Process != nil {
		// Wait returning means only the shell exited: another group member ignoring SIGTERM may
		// outlive the hard timeout, as escalate.Stop() cancelled its killer.
		_ = killGroup(cmd.Process.Pid, syscall.SIGKILL)
	}

	result := Result{
		Output: collector.finalLines(), Truncated: collector.isTruncated(),
		TimedOut: timedOut, Cancelled: cancelled,
	}
	if waitErr == nil {
		return result, nil
	}
	var exitErr *exec.ExitError
	hasExitErr := errors.As(waitErr, &exitErr)
	if hasExitErr {
		result.ExitCode = exitErr.ExitCode()
	}
	if errors.Is(waitErr, exec.ErrWaitDelay) {
		// A script can exit successfully while a background child holds stdout open: WaitDelay
		// stops waiting; take the exit code from ProcessState, mark incomplete.
		if !hasExitErr && cmd.ProcessState != nil {
			result.ExitCode = cmd.ProcessState.ExitCode()
		}
		result.Incomplete = true
		return result, nil
	}
	if hasExitErr {
		return result, nil
	}
	if timedOut || cancelled {
		// Killed by our own cancellation or timeout: Wait's error is "signal: killed"; TimedOut and
		// Cancelled say why, so this is a normal unsuccessful result.
		return result, nil
	}
	return Result{}, waitErr
}
