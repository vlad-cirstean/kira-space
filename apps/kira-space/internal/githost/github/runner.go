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

// versionProbeTimeout, authProbeTimeout and apiTimeout are the only timeouts: a wedged `gh` cannot
// hang a Status.
const (
	versionProbeTimeout = 5 * time.Second
	authProbeTimeout    = 10 * time.Second
	apiTimeout          = 10 * time.Second
)

// maxStdoutBytes and maxStderrBytes bound retained child output; 64 MiB of stdout fits OpenPulls'
// worst case.
var (
	maxStdoutBytes = 64 << 20
	maxStderrBytes = 1 << 20
)

// boundedWriter retains at most max bytes and records overflow; Write reports a full write, as an
// error would SIGPIPE `gh`.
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

// ghHygieneEnv is appended last: no prompts, pager, ANSI, update check or GH_REPO; LC_ALL=C. Tokens
// are never touched.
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

type Spec struct {
	Args    []string
	Timeout time.Duration
}

type Result struct {
	Stdout          []byte
	Stderr          []byte
	ExitCode        int
	StdoutTruncated bool
}

// Runner is the spawn seam: one buffered method, as every `gh` call is small and short-lived.
type Runner interface {
	Run(ctx context.Context, ghPath string, spec Spec) (Result, error)
}

func NewExecRunner() Runner { return execRunner{} }

type execRunner struct{}

// gracefulStopDelay: after cancellation the group gets SIGTERM, then SIGKILL after this long; a var
// so runner_test.go can shorten it.
var gracefulStopDelay = 2 * time.Second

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
	// Own process group, so a group signal reaches whatever `gh` forks.
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	// stopEscalate is stopped after cmd.Run returns: a late SIGKILL could hit a group that reused
	// the pid. No lock: Run blocks until Cancel finishes.
	stopEscalate := procgroup.GracefulCancel(cmd, gracefulStopDelay, killGroup)

	stdout := &boundedWriter{max: maxStdoutBytes}
	stderr := &boundedWriter{max: maxStderrBytes}
	cmd.Stdout = stdout
	cmd.Stderr = stderr

	runErr := cmd.Run()
	stopEscalate()

	// A runCtx deadline or outer cancellation is a genuine error, never folded into
	// Result.ExitCode.
	if runCtx.Err() != nil {
		return Result{}, runCtx.Err()
	}

	if runErr != nil {
		var exitErr *exec.ExitError
		if errors.As(runErr, &exitErr) {
			return Result{Stdout: stdout.buf.Bytes(), Stderr: stderr.buf.Bytes(), ExitCode: exitErr.ExitCode(), StdoutTruncated: stdout.overflow}, nil
		}
		return Result{}, runErr
	}
	return Result{Stdout: stdout.buf.Bytes(), Stderr: stderr.buf.Bytes(), StdoutTruncated: stdout.overflow}, nil
}
