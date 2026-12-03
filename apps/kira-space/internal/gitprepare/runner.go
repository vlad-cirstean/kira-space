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

// DefaultPrepareTimeout is the hard timeout a repo gets until it sets worktreePrepareTimeout.
const DefaultPrepareTimeout = 15 * time.Minute

// gracefulStopDelay is SIGTERM's grace before SIGKILL, as in githost/github/runner.go. A var so
// runner_test.go can shorten it.
var gracefulStopDelay = 2 * time.Second

// Spec is one prepare-script invocation. Shell, LoginShell and Script go to BuildArgv; Env is the full child environment (BuildEnv's output), never appended to os.Environ() again.
type Spec struct {
	Shell      string
	LoginShell bool
	Script     string
	Dir        string
	Env        []string
	// Timeout is the hard deadline for the whole run; required (> 0).
	Timeout time.Duration
	// OnBatch, when non-nil, receives every throttled, capped batch of sanitized output lines as they arrive, never after Run returns.
	// It may run on another goroutine; callers touching shared state must synchronize (gitsession's conn.Emit does).
	OnBatch func([]Line)
	// Wrap is an argv prefix the shell command runs behind, such as a sandbox runner and its profile.
	Wrap []string
	// OnStart, when non-nil, is called with the child's pid right after it starts.
	OnStart func(pid int)
}

// Result is Run's outcome; Output is the final capped, sanitized transcript, not the live stream OnBatch delivered.
type Result struct {
	ExitCode  int
	TimedOut  bool
	Cancelled bool
	Output    []Line
	Truncated bool
	// Incomplete is distinct from Truncated (size cap hit): the script exited successfully but a background process still held stdout or stderr
	// past WaitDelay, so the transcript may miss what it buffered or wrote later.
	Incomplete bool
}

// Runner is the spawn seam gitsession's tests fake; NewOSRunner is the only production implementation.
type Runner interface {
	Run(ctx context.Context, spec Spec) (Result, error)
}

// NewOSRunner returns the real, os/exec-backed Runner.
func NewOSRunner() Runner { return osRunner{} }

type osRunner struct{}

// killGroup is a var so a test can observe whether cmd.Cancel escalated to SIGKILL.
var killGroup = procgroup.Kill

// Run spawns loginshell.BuildArgv(spec.Shell, spec.LoginShell, spec.Script) under spec.Dir and spec.Env, with no stdin and no pty. Setsid makes a group
// signal reach forked children; spec.Timeout or ctx triggers cmd.Cancel's SIGTERM then SIGKILL. Output is sanitized and capped through outputCollector.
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
	// stopEscalate is stopped after cmd.Wait returns: a clean exit on SIGTERM must not leave the timer armed, or a late SIGKILL could hit a group that reused the pid.
	// No lock: Wait blocks until Cancel finishes.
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
		// Wait returning means only cmd.Process (SIGTERM's target, the shell) exited: another group member ignoring SIGTERM may still run, and the escalate.Stop()
		// above cancelled the only thing that would kill it, so it would outlive the hard timeout.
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
		// A script can exit successfully while a background child holds stdout or stderr open: WaitDelay stops waiting and Wait returns a wrapped ErrWaitDelay
		// (alone on a clean exit, joined with the *exec.ExitError otherwise). Not a timeout or spawn failure: take the exit code from cmd.ProcessState when no
		// ExitError gave one, and mark the transcript incomplete rather than discard it.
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
		// Killed by our own cancellation or timeout: Wait's error is "signal: killed", not a spawn failure; TimedOut/Cancelled say what happened,
		// so this is a normal unsuccessful result, not a Go error.
		return result, nil
	}
	return Result{}, waitErr
}
