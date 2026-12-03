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

// versionProbeTimeout, authProbeTimeout and apiTimeout are the only timeouts: every spawn uses one, so a wedged `gh` cannot hang a Status.
const (
	versionProbeTimeout = 5 * time.Second
	authProbeTimeout    = 10 * time.Second
	apiTimeout          = 10 * time.Second
)

// maxStdoutBytes and maxStderrBytes bound retained child output. 64 MiB of stdout derives from the OpenPulls worst case
// (a 100-item page of ~450 KiB items).
var (
	maxStdoutBytes = 64 << 20
	maxStderrBytes = 1 << 20
)

// boundedWriter retains at most max bytes and records overflow. Write always reports a full write: an error would
// end os/exec's copy and SIGPIPE `gh`, reading as a failed exit instead of an oversize body.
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

// ghHygieneEnv is appended after os.Environ() (later entries win):
//   - GH_PROMPT_DISABLED=1: never block on a prompt.
//   - GH_NO_UPDATE_NOTIFIER=1: no background release check.
//   - GH_PAGER=, PAGER=cat: gh has no --no-pager flag.
//   - NO_COLOR=1, CLICOLOR=0: no ANSI in parsed output.
//   - GH_REPO= cleared: an inherited value would retarget every `gh api` call.
//   - GIT_TERMINAL_PROMPT=0: gh shells out to git for credential checks.
//   - LC_ALL=C: errors.go classifies by English substring.
//
// GH_TOKEN and GITHUB_TOKEN are deliberately absent: inherited from the process environment, never read,
// overridden, cleared or logged.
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

// Spec is one `gh` invocation. Args excludes "gh" (Runner owns the path); no shell is involved.
type Spec struct {
	Args    []string
	Timeout time.Duration
}

// Result is the raw outcome of one Spec; classify (errors.go) interprets it.
type Result struct {
	Stdout   []byte
	Stderr   []byte
	ExitCode int
	// StdoutTruncated is true when stdout exceeded maxStdoutBytes; Stdout then holds only the prefix.
	StdoutTruncated bool
}

// Runner is the spawn seam: one buffered method, since every `gh` call is small and short-lived (unlike gitclient's streaming Process).
type Runner interface {
	Run(ctx context.Context, ghPath string, spec Spec) (Result, error)
}

// NewExecRunner returns the real, os/exec-backed Runner.
func NewExecRunner() Runner { return execRunner{} }

type execRunner struct{}

// gracefulStopDelay: on cancellation the process group gets SIGTERM, then SIGKILL after this long. A var so
// runner_test.go can shorten it.
var gracefulStopDelay = 2 * time.Second

// killGroup is a var so a test can observe whether cmd.Cancel escalated to SIGKILL.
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
	// Own process group, so a group signal reaches whatever `gh` forks (as gitclient/runner.go does).
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	// stopEscalate is stopped after cmd.Run returns: a clean exit on SIGTERM must not leave the timer armed, or a late SIGKILL could hit a group that reused the pid.
	// No lock: Run blocks until Cancel has finished.
	stopEscalate := procgroup.GracefulCancel(cmd, gracefulStopDelay, killGroup)

	stdout := &boundedWriter{max: maxStdoutBytes}
	stderr := &boundedWriter{max: maxStderrBytes}
	cmd.Stdout = stdout
	cmd.Stderr = stderr

	runErr := cmd.Run()
	stopEscalate()

	// A runCtx deadline or outer cancellation is a genuine error, never folded into Result.ExitCode;
	// the caller turns it into the "did not respond" notFound.
	if runCtx.Err() != nil {
		return Result{}, runCtx.Err()
	}

	if runErr != nil {
		var exitErr *exec.ExitError
		if errors.As(runErr, &exitErr) {
			return Result{Stdout: stdout.buf.Bytes(), Stderr: stderr.buf.Bytes(), ExitCode: exitErr.ExitCode(), StdoutTruncated: stdout.overflow}, nil
		}
		// Could not start, or a reap failure: no exit code.
		return Result{}, runErr
	}
	return Result{Stdout: stdout.buf.Bytes(), Stderr: stderr.buf.Bytes(), StdoutTruncated: stdout.overflow}, nil
}
