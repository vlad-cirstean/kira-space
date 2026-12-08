package gitprepare

import (
	"context"
	"errors"
	"slices"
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
func NewOSRunner() Runner { return spawnRunner{spawn: procgroup.RunSession} }

// Spawn starts argv and follows it to its end, as procgroup.RunSession does.
type Spawn func(ctx context.Context, argv []string, o procgroup.Opts) (procgroup.Exit, error)

// NewSpawnRunner is a Runner whose scripts start through spawn: a host's runner session instead of
// a child of this process.
func NewSpawnRunner(spawn Spawn) Runner { return spawnRunner{spawn: spawn} }

type spawnRunner struct{ spawn Spawn }

var killGroup = procgroup.Kill

// Run spawns the script under spec.Dir and spec.Env; Setsid reaches forked children, timeout or ctx
// sends SIGTERM then SIGKILL.
func (r spawnRunner) Run(ctx context.Context, spec Spec) (Result, error) {
	if spec.Timeout <= 0 {
		return Result{}, errors.New("gitprepare: Spec.Timeout must be positive")
	}
	argv := append(slices.Clone(spec.Wrap), loginshell.BuildArgv(spec.Shell, spec.LoginShell, spec.Script)...)
	collector := newOutputCollector(spec.OnBatch)
	exit, err := r.spawn(ctx, argv, procgroup.Opts{
		Dir: spec.Dir, Env: spec.Env,
		Stdout: collector.stdoutWriter(), Stderr: collector.stderrWriter(),
		Timeout: spec.Timeout, Grace: gracefulStopDelay, Kill: killGroup,
		OnStart: func(pid int) func() {
			if spec.OnStart != nil {
				spec.OnStart(pid)
			}
			return startTicker(collector)
		},
	})
	collector.flush()
	if err != nil {
		return Result{}, err
	}
	return Result{
		ExitCode: exit.Code, TimedOut: exit.TimedOut, Cancelled: exit.Cancelled, Incomplete: exit.Incomplete,
		Output: collector.finalLines(), Truncated: collector.isTruncated(),
	}, nil
}

// startTicker batches the collector's live output every batchInterval; the returned stop waits for
// the ticker goroutine.
func startTicker(collector *outputCollector) (stop func()) {
	done := make(chan struct{})
	exited := make(chan struct{})
	ticker := time.NewTicker(batchInterval)
	go func() {
		defer close(exited)
		defer ticker.Stop()
		for {
			select {
			case <-ticker.C:
				collector.tick()
			case <-done:
				return
			}
		}
	}()
	return func() {
		close(done)
		<-exited
	}
}
