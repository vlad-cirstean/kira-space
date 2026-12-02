package github

import (
	"bytes"
	"context"
	"errors"
	"os"
	"os/exec"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/procgroup"
)

// versionProbeTimeout/authProbeTimeout/apiTimeout are the three named timeouts — every spawn this
// package makes uses exactly one of them, never an undeadlined caller ctx alone (the same reasoning
// gitclient/discovery.go's own versionProbeTimeout documents: a wedged `gh` must not hang whatever
// asked for a Status forever).
const (
	versionProbeTimeout = 5 * time.Second
	authProbeTimeout    = 10 * time.Second
	apiTimeout          = 10 * time.Second
)

// maxStdoutBytes/maxStderrBytes bound how much of a child's output this package retains. Stdout is
// a JSON body from GitHub itself: 64 MiB is derived from the OpenPulls worst case (a 100-item page
// of ~450 KiB items), not a guess at "never this large".
var (
	maxStdoutBytes = 64 << 20
	maxStderrBytes = 1 << 20
)

// boundedWriter retains at most max bytes and records that more arrived. Write always reports a
// full write: an error would end os/exec's copy, close the pipe and SIGPIPE `gh`, which would then
// look like a failed exit instead of an oversize body.
type boundedWriter struct {
	buf      bytes.Buffer
	max      int
	overflow bool
}

func (w *boundedWriter) Write(p []byte) (int, error) {
	n := len(p)
	room := w.max - w.buf.Len()
	if room < n {
		w.overflow = true
		p = p[:max(room, 0)]
	}
	w.buf.Write(p)
	return n, nil
}

// ghHygieneEnv is the exact table, appended after os.Environ() (later entries win on a duplicate
// key):
//   - GH_PROMPT_DISABLED=1 — gh must never block on an interactive prompt.
//   - GH_NO_UPDATE_NOTIFIER=1 — suppresses gh's own background release-check network call.
//   - GH_PAGER=, PAGER=cat — the --no-pager equivalent; gh has no --no-pager flag of its own.
//   - NO_COLOR=1, CLICOLOR=0 — no ANSI escapes in output this package parses as JSON/plain text.
//   - GH_REPO= — cleared always: an inherited GH_REPO would silently retarget every `gh api` call
//     away from the --hostname/path this package explicitly builds.
//   - GIT_TERMINAL_PROMPT=0 — gh shells out to git on some code paths (e.g. credential checks).
//   - LC_ALL=C — errors.go classifies by English substring match, exactly like gitclient's own
//     hygieneEnv comment for the identical reason.
//
// Deliberately NOT here, and never anywhere else in this package: GH_TOKEN, GITHUB_TOKEN. Both are
// inherited exactly as the calling process's own environment already has them (os.Environ(), below)
// — never read, overridden, cleared, or logged. This is the literal implementation of "own no
// credentials of any kind".
var ghHygieneEnv = []string{
	"GH_PROMPT_DISABLED=1",
	"GH_NO_UPDATE_NOTIFIER=1",
	"GH_PAGER=",
	"PAGER=cat",
	"NO_COLOR=1",
	"CLICOLOR=0",
	"GH_REPO=",
	"GIT_TERMINAL_PROMPT=0",
	"LC_ALL=C",
}

func buildEnv(base []string) []string {
	env := make([]string, 0, len(base)+len(ghHygieneEnv))
	env = append(env, base...)
	env = append(env, ghHygieneEnv...)
	return env
}

// Spec is one `gh` invocation. Args never includes "gh" itself (Runner owns the binary path); no
// shell is ever involved (os/exec.CommandContext never interprets Args).
type Spec struct {
	Args    []string
	Timeout time.Duration
}

// Result is the raw outcome of one Spec — Classify (errors.go) is what interprets it.
type Result struct {
	Stdout   []byte
	Stderr   []byte
	ExitCode int
	// StdoutTruncated is true when stdout exceeded maxStdoutBytes; Stdout then holds only the prefix.
	StdoutTruncated bool
}

// Runner is the spawn seam — one buffered method, unlike gitclient.Runner's own streaming
// Start/Process split: every `gh` call this package makes is small (a version string, an auth
// status line, a JSON body, bounded by maxStdoutBytes) and none is long-running, so there is no
// case here that needs a streaming Process the way gitclient's `log`/`diff` walks do.
type Runner interface {
	Run(ctx context.Context, ghPath string, spec Spec) (Result, error)
}

// NewExecRunner returns the real, os/exec-backed Runner.
func NewExecRunner() Runner { return execRunner{} }

type execRunner struct{}

// gracefulStopDelay mirrors gitclient/runner.go's own constant of the same name and purpose: on
// cancellation, the child's process group is sent SIGTERM and given this long to exit before
// escalating to SIGKILL. A var, not a const (mirrors internal/preconnect/supervisor.go's own
// killGrace/settleWindow precedent and gitclient/runner.go's own identical fix): runner_test.go
// lowers it so a regression test proving cmd.Cancel's SIGKILL escalation timer is stopped once the
// process exits cleanly doesn't cost 2s of real wall-clock time.
var gracefulStopDelay = 2 * time.Second

// A var, not a plain func (internal/preconnect/supervisor.go's own killSignal is this codebase's
// precedent) so a test can observe whether cmd.Cancel's SIGKILL escalation was actually invoked.
var killGroup = procgroup.Kill

func (execRunner) Run(ctx context.Context, ghPath string, spec Spec) (Result, error) {
	timeout := spec.Timeout
	if timeout <= 0 {
		timeout = apiTimeout
	}
	runCtx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()

	cmd := exec.CommandContext(runCtx, ghPath, spec.Args...)
	cmd.Env = buildEnv(os.Environ())
	// Own process group (F5's own discipline, mirroring gitclient/runner.go:230): a group signal
	// reaches whatever `gh` itself forks, not just the direct child.
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	// stopEscalate is read after cmd.Run() returns, below — without stopping it there, a group that
	// exits cleanly on SIGTERM left this timer armed for the full gracefulStopDelay regardless,
	// and a SIGKILL fired at cmd.Process.Pid's process group after that delay could — narrowly, but
	// — land on an unrelated group that has since reused the same pid. No lock is needed: cmd.Run
	// (Start+Wait) is documented to block until any goroutine running Cancel has finished, which is
	// exactly the happens-before this needs.
	stopEscalate := procgroup.GracefulCancel(cmd, gracefulStopDelay, killGroup)

	stdout := &boundedWriter{max: maxStdoutBytes}
	stderr := &boundedWriter{max: maxStderrBytes}
	cmd.Stdout = stdout
	cmd.Stderr = stderr

	runErr := cmd.Run()
	stopEscalate()

	// runCtx's own deadline (spec.Timeout) or the caller's outer ctx being cancelled is reported as
	// a genuine error — never folded into Result.ExitCode — exactly mirroring
	// gitclient/discovery.go's own probeCtx.Err() check: the caller (discovery.go/api.go here) is
	// what turns this into the "did not respond within Ns" notFound classification.
	if runCtx.Err() != nil {
		return Result{}, runCtx.Err()
	}

	if runErr != nil {
		var exitErr *exec.ExitError
		if errors.As(runErr, &exitErr) {
			return Result{Stdout: stdout.buf.Bytes(), Stderr: stderr.buf.Bytes(), ExitCode: exitErr.ExitCode(), StdoutTruncated: stdout.overflow}, nil
		}
		// Could not even start, or a genuine reap failure — no exit code to report.
		return Result{}, runErr
	}
	return Result{Stdout: stdout.buf.Bytes(), Stderr: stderr.buf.Bytes(), StdoutTruncated: stdout.overflow}, nil
}
