// Package toolexec is the argv-only, bounded-output local-tool runner: SIGTERM-then-SIGKILL
// process-group cancellation, bounded stderr capture and the PATH-then-candidates executable probe.
package toolexec

import (
	"bytes"
	"context"
	"errors"
	"os"
	"os/exec"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/procgroup"
)

// GracefulStopDelay bounds Run's SIGTERM-then-SIGKILL escalation and cmd.WaitDelay; a var so tests
// can shrink it.
var GracefulStopDelay = 2 * time.Second

// MaxDetailBytes bounds the child stderr a caller keeps for a UI string: one line, not a log.
const MaxDetailBytes = 4096

// ExecError is Run's failure for a spawn that exited non-zero, distinct from one that could not
// start.
type ExecError struct {
	ExitCode int
	// Stderr is bounded to MaxDetailBytes and its first line, never verbatim (it may carry a path
	// or typed text).
	Stderr string
}

func (e *ExecError) Error() string {
	if e.Stderr == "" {
		return "exit " + strconv.Itoa(e.ExitCode)
	}
	return "exit " + strconv.Itoa(e.ExitCode) + ": " + e.Stderr
}

func FirstLineBounded(s string, max int) string {
	if i := strings.IndexByte(s, '\n'); i >= 0 {
		s = s[:i]
	}
	s = strings.TrimSpace(s)
	if len(s) > max {
		s = s[:max]
	}
	return s
}

// IsExecutable reports a regular file (or symlink to one) with an executable bit, as exec.LookPath
// checks.
func IsExecutable(stat func(string) (os.FileInfo, error), path string) bool {
	info, err := stat(path)
	if err != nil || info.IsDir() {
		return false
	}
	return info.Mode()&0o111 != 0
}

// Locate finds name via lookPath, then each absolute candidate via stat; probed records every path
// tried so a miss is explainable.
func Locate(lookPath func(string) (string, error), stat func(string) (os.FileInfo, error), name string, candidates []string) (path string, probed []string, found bool) {
	if resolved, err := lookPath(name); err == nil {
		probed = append(probed, resolved)
		return resolved, probed, true
	}
	probed = append(probed, name+" (on PATH)")

	for _, candidate := range candidates {
		probed = append(probed, candidate)
		if IsExecutable(stat, candidate) {
			return candidate, probed, true
		}
	}
	return "", probed, false
}

// A var so a test can observe Run's SIGKILL escalation.
var killGroup = procgroup.Kill

// Run is the argv-only spawn: os/exec never interprets args, so a path or token with a space is one
// argument (no sh, no -c).
func Run(ctx context.Context, path string, args []string) error {
	_, err := spawn(ctx, spec{path: path, args: args, env: os.Environ()})
	return err
}

const MaxStdoutBytes = 1 << 20

// ErrOutputTooLarge is RunIO's refusal when a child writes more than MaxStdoutBytes.
var ErrOutputTooLarge = errors.New("toolexec: child output exceeds limit")

// RunIO is Run with working directory, environment and stdin, returning bounded stdout even
// alongside an *ExecError; empty dir keeps the caller's, env is used as given.
func RunIO(ctx context.Context, path string, args []string, dir string, env []string, stdin []byte) ([]byte, error) {
	return spawn(ctx, spec{path: path, args: args, dir: dir, env: env, stdin: stdin, capture: true})
}

// RunIOTracked is RunIO that calls onStart with the pid and gets a done func called after the child
// is reaped.
func RunIOTracked(ctx context.Context, path string, args []string, dir string, env []string, stdin []byte, onStart func(pid int) (done func())) ([]byte, error) {
	return spawn(ctx, spec{path: path, args: args, dir: dir, env: env, stdin: stdin, capture: true, onStart: onStart})
}

// Tail is RunIOTail's capture: the last stdout bytes and whether earlier ones were dropped.
type Tail struct {
	Stdout    []byte
	Truncated bool
}

// RunIOTail is RunIO for endless output: it keeps the last tail bytes, returned even when ctx ends
// the run or the child fails.
func RunIOTail(ctx context.Context, path string, args []string, dir string, env []string, stdin []byte, tail int) (Tail, error) {
	var t Tail
	sp := spec{path: path, args: args, dir: dir, env: env, stdin: stdin, capture: true, tail: &tailBuffer{max: tail}}
	_, err := spawn(ctx, sp)
	t.Stdout, t.Truncated = sp.tail.bytes()
	return t, err
}

type spec struct {
	path, dir string
	args, env []string
	stdin     []byte
	capture   bool
	onStart   func(pid int) (done func())
	// tail, when set, replaces the bounded stdout capture.
	tail *tailBuffer
}

// tailBuffer keeps the last max bytes, compacting only when twice full so each byte is copied a
// bounded number of times.
type tailBuffer struct {
	max     int
	buf     []byte
	dropped bool
	mu      sync.Mutex
}

func (b *tailBuffer) Write(p []byte) (int, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.buf = append(b.buf, p...)
	if len(b.buf) > 2*b.max {
		b.cut()
	}
	return len(p), nil
}

func (b *tailBuffer) cut() {
	if len(b.buf) > b.max {
		b.buf = append(b.buf[:0], b.buf[len(b.buf)-b.max:]...)
		b.dropped = true
	}
}

func (b *tailBuffer) bytes() ([]byte, bool) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.cut()
	return b.buf, b.dropped
}

type boundedBuffer struct {
	buf      bytes.Buffer
	overflow bool
}

func (b *boundedBuffer) Write(p []byte) (int, error) {
	if b.buf.Len()+len(p) > MaxStdoutBytes {
		b.overflow = true
		return 0, ErrOutputTooLarge
	}
	return b.buf.Write(p)
}

func spawn(ctx context.Context, sp spec) ([]byte, error) {
	cmd := exec.CommandContext(ctx, sp.path, sp.args...)
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.Env = sp.env
	cmd.Dir = sp.dir
	stopEscalate := procgroup.GracefulCancel(cmd, GracefulStopDelay, killGroup)

	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	var stdout boundedBuffer
	if sp.capture {
		cmd.Stdout = &stdout
		if sp.tail != nil {
			cmd.Stdout = sp.tail
		}
		cmd.Stdin = bytes.NewReader(sp.stdin)
	}
	var err error
	if sp.onStart == nil {
		err = cmd.Run()
	} else if err = cmd.Start(); err == nil {
		done := sp.onStart(cmd.Process.Pid)
		err = cmd.Wait()
		if done != nil {
			done()
		}
	}
	// On timeout or cancel a SIGTERM-ignoring group member can outlive the child and stopEscalate
	// would disarm its SIGKILL, so kill the group outright first.
	if ctx.Err() != nil && cmd.Process != nil {
		_ = procgroup.Kill(cmd.Process.Pid, syscall.SIGKILL)
	}
	stopEscalate()
	if stdout.overflow {
		return nil, ErrOutputTooLarge
	}
	if err == nil {
		return stdout.buf.Bytes(), nil
	}
	var exitErr *exec.ExitError
	if errors.As(err, &exitErr) {
		return stdout.buf.Bytes(), &ExecError{ExitCode: exitErr.ExitCode(), Stderr: FirstLineBounded(stderr.String(), MaxDetailBytes)}
	}
	return nil, err
}
