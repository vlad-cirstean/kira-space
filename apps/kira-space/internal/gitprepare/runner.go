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

// DefaultPrepareTimeout is the hard timeout a repo gets until it sets worktreePrepareTimeout ( F2;
// supersedes G25 fixed cap).
const DefaultPrepareTimeout = 15 * time.Minute

// gracefulStopDelay is SIGTERM's grace before SIGKILL, as in githost/github/runner.go. A var so
// runner_test.go can shorten it.
var gracefulStopDelay = 2 * time.Second

// Spec is one prepare-script invocation — everything Run needs. Shell/LoginShell/Script are fed
// straight to BuildArgv; Env is the FULL child environment (BuildEnv's own output, never appended
// to os.Environ() a second time by this file).
type Spec struct {
	Shell      string
	LoginShell bool
	Script     string
	Dir        string
	Env        []string
	// Timeout is the hard deadline for the whole run; required (> 0).
	Timeout time.Duration
	// OnBatch, when non-nil, is called with every throttled, capped batch of sanitized output
	// lines as they arrive — never called again after Run returns. May be called from a
	// goroutine other than Run's own caller; callers that touch shared state from it must
	// synchronize themselves (gitsession's own conn.Emit already does).
	OnBatch func([]Line)
	// Wrap is an argv prefix the shell command runs behind, such as a sandbox runner and its profile.
	Wrap []string
	// OnStart, when non-nil, is called with the child's pid right after it starts.
	OnStart func(pid int)
}

// Result is Run's own outcome — Output is the FINAL, capped/sanitized transcript (never the live
// stream OnBatch already delivered piecemeal).
type Result struct {
	ExitCode  int
	TimedOut  bool
	Cancelled bool
	Output    []Line
	Truncated bool
	// Incomplete is the signal, distinct from Truncated (which means "hit the
	// size cap"): true when the script itself exited successfully but a background process it
	// spawned still held stdout/stderr open past WaitDelay, so the transcript may be missing
	// whatever that lingering process still had buffered or went on to write.
	Incomplete bool
}

// Runner is the spawn seam — the one thing gitsession's own tests fake; NewOSRunner is the only
// production implementation.
type Runner interface {
	Run(ctx context.Context, spec Spec) (Result, error)
}

// NewOSRunner returns the real, os/exec-backed Runner.
func NewOSRunner() Runner { return osRunner{} }

type osRunner struct{}

// A var, not a plain func (internal/preconnect/supervisor.go's own killSignal is this codebase's
// precedent) so a test can observe whether cmd.Cancel's SIGKILL escalation was actually invoked.
var killGroup = procgroup.Kill

// Run spawns loginshell.BuildArgv(spec.Shell, spec.LoginShell, spec.Script) under spec.Dir/spec.Env. stdin
// is never set (os/exec reads the null device): no inherited stdin, no pty. Setsid makes a group signal
// reach forked children. spec.Timeout layers onto ctx; either triggers cmd.Cancel's SIGTERM-then-SIGKILL.
// Output is sanitized, capped and streamed through outputCollector, never buffered raw.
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
	// stopEscalate is stopped after cmd.Wait returns: a group exiting cleanly on SIGTERM must not leave the
	// timer armed, or a late SIGKILL could hit an unrelated group that reused the pid. No lock: Wait blocks
	// until Cancel finishes.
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
		// Wait returning only means cmd.Process (SIGTERM's own direct target, the shell) has exited
		// — any OTHER process-group member that ignores SIGTERM can still be running, and
		// escalate.Stop() just above cancelled the only thing that would otherwise have killed it,
		// letting it outlive the documented hard timeout.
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
		// A script can exit successfully while a background child holds stdout/stderr open: WaitDelay then
		// stops waiting and Wait returns a wrapped ErrWaitDelay (alone on a clean exit, joined with the
		// *exec.ExitError on non-zero). Not a timeout or spawn failure: take the exit code from
		// cmd.ProcessState when no ExitError supplied one, and mark the transcript possibly incomplete
		// instead of discarding it.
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
		// The process was killed by our own cancellation/timeout — Wait's error in that case is
		// "signal: killed" or similar, not a genuine spawn failure; TimedOut/Cancelled already say
		// what happened, so this is a normal (if unsuccessful) result, not a Go error.
		return result, nil
	}
	return Result{}, waitErr
}
