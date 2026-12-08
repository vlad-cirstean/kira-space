package github

import (
	"bytes"
	"context"
	"log/slog"
	"os"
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

// gracefulStopDelay is the SIGTERM-to-SIGKILL grace and WaitDelay; a var so runner_test.go can
// shorten it.
var gracefulStopDelay = 2 * time.Second

var killGroup = procgroup.Kill

func (execRunner) Run(ctx context.Context, ghPath string, spec Spec) (Result, error) {
	timeout := spec.Timeout
	if timeout <= 0 {
		timeout = apiTimeout
	}
	stdout := &boundedWriter{max: maxStdoutBytes}
	stderr := &boundedWriter{max: maxStderrBytes}
	exit, err := procgroup.RunSession(ctx, append([]string{ghPath}, spec.Args...), procgroup.Opts{
		Env: buildEnv(os.Environ()), Stdout: stdout, Stderr: stderr,
		Timeout: timeout, Grace: gracefulStopDelay, Kill: killGroup,
	})
	switch {
	case err != nil:
		return Result{}, err
	// A deadline or cancellation is a genuine error, never folded into Result.ExitCode.
	case exit.TimedOut:
		return Result{}, context.DeadlineExceeded
	case exit.Cancelled:
		return Result{}, ctx.Err()
	}
	if exit.Incomplete {
		// gh exited but a process it left held its output past gracefulStopDelay; a cut body fails
		// JSON decoding.
		slog.Warn("github: gh output may be incomplete", "scope", "githost")
	}
	return Result{Stdout: stdout.buf.Bytes(), Stderr: stderr.buf.Bytes(), ExitCode: exit.Code, StdoutTruncated: stdout.overflow}, nil
}
