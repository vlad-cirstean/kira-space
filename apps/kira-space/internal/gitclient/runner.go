// Package gitclient spawns the user's own `git` through os/exec and owns every process run against
// a repository.
// It has no Wails dependency; bridge/git.go adapts its types to bound services.
package gitclient

import (
	"bytes"
	"context"
	"errors"
	"io"
	"io/fs"
	"os"
	"os/exec"
	"strings"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/procgroup"
)

// Spec is one git invocation; Args excludes "git" and no shell runs, so a ref or path cannot inject
// argv.
type Spec struct {
	Dir string
	// Args is the subcommand and its arguments.
	Args []string
	// ReadOnly appends --no-optional-locks so a read never trips a concurrent write's lock; never
	// set for a write.
	ReadOnly bool
	// Stdin requests a writable stdin pipe; catfile writes one revision per line to a persistent
	// `cat-file --batch`.
	Stdin bool
	// Env is appended after hygieneEnv, so it wins duplicate keys; the askpass broker's variables
	// use it.
	Env []string
	// OnStderr receives each chunk before it joins the bounded buffer; never called after Wait, and
	// a panic kills the drain.
	OnStderr func([]byte)
	// Setsid drops the controlling terminal; ssh prompts, gpg pinentry and merge drivers would
	// otherwise hang Repo.Write.
	Setsid bool
	// OKExits are exit codes read as an answer, not a failure (`merge-base --is-ancestor` exiting
	// 1); the op log records them ok.
	OKExits []int
	// StdoutTail above zero keeps only the last bytes of stdout on the buffered Run path
	// (Result.StdoutTruncated); zero keeps all.
	StdoutTail int
	// buffered is Run's signal: a plain io.Writer lets WaitDelay force-close the pipe a grandchild
	// holds.
	buffered bool
}

// Result is one Spec's raw outcome; porcelain interprets Stdout and Stderr.
type Result struct {
	Stdout   []byte
	Stderr   []byte
	ExitCode int
	// StdoutTruncated says Stdout is the last StdoutTail bytes of a longer stream.
	StdoutTruncated bool
}

// gracefulStopDelay is the SIGTERM-to-SIGKILL window for the process group; a var so tests can
// shorten it.
var gracefulStopDelay = 2 * time.Second

// maxStderrBytes and stderrTruncationMarker bound retained stderr, which is attacker-adjacent (a
// hook, a remote's message) and lands in errors.
const maxStderrBytes = 1 << 20

const stderrTruncationMarker = "\n…[stderr truncated]"

// configOverrides are `-c` options placed first on every spawn:
//   - core.quotepath=false: UTF-8 paths, not octal escapes.
//   - core.precomposeunicode=true: `status` agrees with index and tree.
//   - color.ui=false, color.diff=false: no ANSI (color.diff outranks color.ui and breaks
//     `patch-id`).
//   - log.showSignature=false: no PGP blocks in log records.
//   - i18n.logOutputEncoding=UTF-8: known commit encoding.
//   - diff.suppressBlankEmpty=false: a bare blank context line breaks parseOneHunk.
//   - core.fsmonitor=false: a repo's own fsmonitor command never runs unsandboxed in Kira's git
//     (an agent controls the config of a worktree it can write).
var configOverrides = []string{
	"-c", "core.quotepath=false",
	"-c", "core.precomposeunicode=true",
	"-c", "color.ui=false",
	"-c", "color.diff=false",
	"-c", "log.showSignature=false",
	"-c", "i18n.logOutputEncoding=UTF-8",
	"-c", "diff.suppressBlankEmpty=false",
	"-c", "core.fsmonitor=false",
}

// hygieneEnv is appended to the base environment on every spawn (later entries win):
//   - GIT_TERMINAL_PROMPT=0: no credential prompt.
//   - GIT_OPTIONAL_LOCKS=0: some subcommands honour only the env var.
//   - GIT_PAGER=cat: some plumbing ignores --no-pager.
//   - GIT_EDITOR=true: else `merge --continue` blocks forever.
//   - LC_ALL=C: errors.go classifies English stderr.
var hygieneEnv = []string{
	"GIT_TERMINAL_PROMPT=0",
	"GIT_OPTIONAL_LOCKS=0",
	"GIT_PAGER=cat",
	"GIT_EDITOR=true",
	"LC_ALL=C",
}

// gitRedirectEnvKeys retarget a spawn away from Spec.Dir when inherited; strip them, since git does
// not treat an empty GIT_DIR as unset.
var gitRedirectEnvKeys = []string{
	"GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR", "GIT_NAMESPACE",
}

func stripEnvKeys(base []string, keys []string) []string {
	out := make([]string, 0, len(base))
	for _, kv := range base {
		key, _, _ := strings.Cut(kv, "=")
		stripped := false
		for _, k := range keys {
			if key == k {
				stripped = true
				break
			}
		}
		if !stripped {
			out = append(out, kv)
		}
	}
	return out
}

// buildEnv returns one spawn's environment, pure for tests: base minus gitRedirectEnvKeys, then
// hygieneEnv, then extra, which wins.
func buildEnv(base []string, extra []string) []string {
	base = stripEnvKeys(base, gitRedirectEnvKeys)
	env := make([]string, 0, len(base)+len(hygieneEnv)+len(extra))
	env = append(env, base...)
	env = append(env, hygieneEnv...)
	env = append(env, extra...)
	return env
}

// buildArgv puts configOverrides first, then --no-pager (a missing pager must never run),
// --no-optional-locks for reads, then the caller's arguments.
func buildArgv(spec Spec) []string {
	argv := make([]string, 0, len(configOverrides)+len(spec.Args)+2)
	argv = append(argv, configOverrides...)
	argv = append(argv, "--no-pager")
	if spec.ReadOnly {
		argv = append(argv, "--no-optional-locks")
	}
	argv = append(argv, spec.Args...)
	return argv
}

// Process is one running git child; its methods are safe from the starting goroutine, Stdout from
// another.
type Process interface {
	// Stdout reaches EOF once every write-end holder closes it; a lingering grandchild cannot delay
	// that, since Close signals the process group.
	Stdout() io.ReadCloser
	// Stdin is nil unless Spec.Stdin was set; closing it lets a persistent process exit cleanly.
	Stdin() io.WriteCloser
	// Wait blocks until the child exited and stderr drained, then reports the outcome.
	Wait() (Result, error)
	// Close stops a running child (group SIGTERM, SIGKILL after gracefulStopDelay), closes Stdout
	// and waits; idempotent.
	Close() error
}

// Runner is the spawn seam: one method, so a buffered read is a drained streaming read.
type Runner interface {
	Start(ctx context.Context, gitPath string, spec Spec) (Process, error)
}

// Run starts spec, captures output and waits; err is non-nil only when the process could not start
// or be reaped.
func Run(ctx context.Context, r Runner, gitPath string, spec Spec) (Result, error) {
	spec.buffered = true
	p, err := r.Start(ctx, gitPath, spec)
	if err != nil {
		return Result{}, err
	}
	res, waitErr := p.Wait()
	if waitErr != nil {
		return Result{}, waitErr
	}
	return res, nil
}

// killGroup signals pid's whole process group, reaching grandchildren (ssh, hooks); a var so tests
// see the SIGKILL escalation.
var killGroup = procgroup.Kill

// killAndWait is Close's path: group SIGTERM, armed SIGKILL, wait, disarm; cmd.Cancel's timer
// covers only ctx cancellation.
func killAndWait(pid int, wait func()) {
	_ = killGroup(pid, syscall.SIGTERM)
	escalate := time.AfterFunc(gracefulStopDelay, func() {
		_ = killGroup(pid, syscall.SIGKILL)
	})
	wait()
	escalate.Stop()
}

// EnvSource is the base environment of git children: Env waits for the user environment (writes run
// hooks), Current never waits (reads).
type EnvSource interface {
	Env() []string
	Current() []string
}

// pinnedRunner sets GIT_COMMON_DIR on every spawn, so a rewritten commondir or .git pointer file
// in a worktree an agent can write never redirects Kira's git to another config. Spec.Env wins.
type pinnedRunner struct {
	Runner
	commonDir string
}

// PinCommonDir wraps r so every spawn runs against commonDir; a submodule child drops it through
// git's own local_repo_env. An empty commonDir returns r.
func PinCommonDir(r Runner, commonDir string) Runner {
	if commonDir == "" {
		return r
	}
	return pinnedRunner{Runner: r, commonDir: commonDir}
}

func (p pinnedRunner) Start(ctx context.Context, gitPath string, spec Spec) (Process, error) {
	spec.Env = append([]string{"GIT_COMMON_DIR=" + p.commonDir}, spec.Env...)
	return p.Runner.Start(ctx, gitPath, spec)
}

type execRunner struct{ env EnvSource }

// NewExecRunner runs git with the process environment.
func NewExecRunner() Runner { return execRunner{} }

// NewUserExecRunner runs git with src as the base environment, so hooks see the user's login shell
// environment.
func NewUserExecRunner(src EnvSource) Runner { return execRunner{env: src} }

func (r execRunner) baseEnv(spec Spec) []string {
	switch {
	case r.env == nil:
		return os.Environ()
	case spec.ReadOnly:
		return r.env.Current()
	default:
		return r.env.Env()
	}
}

func (r execRunner) Start(ctx context.Context, gitPath string, spec Spec) (Process, error) {
	if spec.Dir != "" {
		if _, err := os.Stat(spec.Dir); errors.Is(err, fs.ErrNotExist) {
			return nil, ErrDirMissing
		}
	}
	cmd := exec.CommandContext(ctx, gitPath, buildArgv(spec)...)
	cmd.Dir = spec.Dir
	cmd.Env = buildEnv(r.baseEnv(spec), spec.Env)
	// Own process group per child, so a group signal reaches what it forked.
	if spec.Setsid {
		cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	} else {
		cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	}
	// Group SIGTERM then SIGKILL: WaitDelay reaches only the direct child. reap stops stopEscalate
	// after Wait, so a late SIGKILL never hits a reused pid.
	stopEscalate := procgroup.GracefulCancel(cmd, gracefulStopDelay, killGroup)

	if spec.buffered {
		return startBuffered(cmd, spec, stopEscalate)
	}
	return startStreaming(cmd, spec, stopEscalate)
}

// startStreaming is Start's non-buffered path: the caller reads *Pipe(), for incremental readers
// that must not buffer all output.
func startStreaming(cmd *exec.Cmd, spec Spec, stopEscalate func()) (Process, error) {
	stdout, err := cmd.StdoutPipe()
	if err != nil {
		return nil, err
	}
	stderrPipe, err := cmd.StderrPipe()
	if err != nil {
		return nil, err
	}
	var stdin io.WriteCloser
	if spec.Stdin {
		stdin, err = cmd.StdinPipe()
		if err != nil {
			return nil, err
		}
	}

	if err := cmd.Start(); err != nil {
		return nil, err
	}

	p := &execProcess{
		cmd: cmd, stdout: stdout, stdin: stdin,
		stderr: &boundedWriter{max: maxStderrBytes}, stderrDone: make(chan struct{}),
		onStderr:     spec.OnStderr,
		stopEscalate: stopEscalate,
	}
	go p.drainStderr(stderrPipe)
	return p, nil
}

// startBuffered is Run's path: plain io.Writers let WaitDelay force-close the pipe against a hook's
// background process.
func startBuffered(cmd *exec.Cmd, spec Spec, stopEscalate func()) (Process, error) {
	if spec.Stdin {
		// No caller combines Stdin with the buffered path: refused rather than ignored, so a future
		// caller keeps its pipe.
		return nil, errors.New("gitclient: Spec.Stdin is not supported on the buffered Run path")
	}
	var stdout bytes.Buffer
	stderr := &boundedWriter{max: maxStderrBytes}
	cmd.Stdout = &stdout
	var tail *tailWriter
	if spec.StdoutTail > 0 {
		tail = &tailWriter{max: spec.StdoutTail}
		cmd.Stdout = tail
	}
	cmd.Stderr = &stderrTee{onStderr: spec.OnStderr, dest: stderr}

	if err := cmd.Start(); err != nil {
		return nil, err
	}
	return &bufferedExecProcess{cmd: cmd, stdout: &stdout, tail: tail, stderr: stderr, stopEscalate: stopEscalate}, nil
}

// tailWriter keeps the last max bytes, compacting only when twice full, so each byte copies a
// bounded number of times.
type tailWriter struct {
	buf       []byte
	max       int
	truncated bool
}

func (w *tailWriter) Write(p []byte) (int, error) {
	n := len(p)
	if len(p) > w.max {
		p = p[len(p)-w.max:]
		w.buf = w.buf[:0]
		w.truncated = true
	}
	w.buf = append(w.buf, p...)
	if len(w.buf) > 2*w.max {
		w.buf = append(w.buf[:0], w.buf[len(w.buf)-w.max:]...)
		w.truncated = true
	}
	return n, nil
}

func (w *tailWriter) bytes() ([]byte, bool) {
	if len(w.buf) > w.max {
		return w.buf[len(w.buf)-w.max:], true
	}
	return w.buf, w.truncated
}

// stderrTee is startBuffered's cmd.Stderr: each Write goes to onStderr, then dest.
type stderrTee struct {
	onStderr func([]byte)
	dest     *boundedWriter
}

func (t *stderrTee) Write(p []byte) (int, error) {
	if t.onStderr != nil {
		t.onStderr(p)
	}
	return t.dest.Write(p)
}

// boundedWriter caps retained bytes, appends stderrTruncationMarker and discards the rest; the
// drain goroutine is its only writer, so it is not concurrency-safe.
type boundedWriter struct {
	buf bytes.Buffer
	max int
}

func (w *boundedWriter) Write(p []byte) (int, error) {
	n := len(p)
	remaining := w.max - w.buf.Len()
	switch {
	case remaining <= 0:
		// Already at or past the cap: the marker was appended earlier.
	case len(p) > remaining:
		w.buf.Write(p[:remaining])
		w.buf.WriteString(stderrTruncationMarker)
	default:
		w.buf.Write(p)
	}
	return n, nil
}

// execProcess is the real Process; waitOnce keeps cmd.Wait() single, so Wait and Close cannot race
// Go's "Wait was already called" panic.
type execProcess struct {
	cmd    *exec.Cmd
	stdout io.ReadCloser
	stdin  io.WriteCloser
	stderr *boundedWriter
	// onStderr tees stderr chunks; nil unless a caller sets it.
	onStderr func([]byte)
	// stopEscalate stops cmd.Cancel's SIGKILL timer; reap calls it once Wait confirms exit, so a
	// clean SIGTERM exit leaves no timer.
	stopEscalate func()

	stderrDone chan struct{}

	waitOnce   sync.Once
	waitResult Result
	waitErr    error

	closeOnce sync.Once
}

func (p *execProcess) Stdout() io.ReadCloser { return p.stdout }
func (p *execProcess) Stdin() io.WriteCloser { return p.stdin }

// drainStderr reads fixed chunks, not io.Copy, so onStderr sees each chunk once from the same read
// the buffer gets.
func (p *execProcess) drainStderr(r io.Reader) {
	buf := make([]byte, 32*1024)
	for {
		n, err := r.Read(buf)
		if n > 0 {
			chunk := buf[:n]
			if p.onStderr != nil {
				p.onStderr(chunk)
			}
			_, _ = p.stderr.Write(chunk)
		}
		if err != nil {
			break
		}
	}
	close(p.stderrDone)
}

func (p *execProcess) reap() {
	// Drain stderr fully before Wait reaps: reaping first can race the last read and truncate the
	// message a classified failure needs.
	<-p.stderrDone
	err := p.cmd.Wait()
	p.stopEscalate()
	if err != nil {
		var exitErr *exec.ExitError
		if errors.As(err, &exitErr) {
			p.waitResult = Result{Stderr: p.stderr.buf.Bytes(), ExitCode: exitErr.ExitCode()}
			return
		}
		// Could not start, or a real reap failure: no exit code.
		p.waitErr = err
		return
	}
	p.waitResult = Result{Stderr: p.stderr.buf.Bytes(), ExitCode: 0}
}

func (p *execProcess) Wait() (Result, error) {
	p.waitOnce.Do(p.reap)
	return p.waitResult, p.waitErr
}

func (p *execProcess) Close() error {
	p.closeOnce.Do(func() {
		// Closing Stdout first unblocks a concurrent reader however long the kill takes.
		_ = p.stdout.Close()
		if p.stdin != nil {
			_ = p.stdin.Close()
		}
		if p.cmd.Process != nil {
			killAndWait(p.cmd.Process.Pid, func() { _, _ = p.Wait() })
		}
	})
	return nil
}

// bufferedExecProcess is Run's Process: cmd's copy goroutines capture output and Wait's Result
// carries it; waitOnce guards cmd.Wait().
type bufferedExecProcess struct {
	cmd          *exec.Cmd
	stdout       *bytes.Buffer
	tail         *tailWriter
	stderr       *boundedWriter
	stopEscalate func()

	waitOnce   sync.Once
	waitResult Result
	waitErr    error

	closeOnce sync.Once
}

func (p *bufferedExecProcess) Stdout() io.ReadCloser { return io.NopCloser(bytes.NewReader(nil)) }
func (p *bufferedExecProcess) Stdin() io.WriteCloser { return nil }

func (p *bufferedExecProcess) reap() {
	err := p.cmd.Wait()
	p.stopEscalate()
	// ProcessState is set when the direct child exits, before WaitDelay's I/O phase; "WaitDelay
	// expired" (a grandchild holding the pipe) is not a reap failure.
	if p.cmd.ProcessState != nil {
		p.waitResult = Result{Stdout: p.stdout.Bytes(), Stderr: p.stderr.buf.Bytes(), ExitCode: p.cmd.ProcessState.ExitCode()}
		if p.tail != nil {
			p.waitResult.Stdout, p.waitResult.StdoutTruncated = p.tail.bytes()
		}
		return
	}
	// Could not start, or a real reap failure: no exit code.
	p.waitErr = err
}

func (p *bufferedExecProcess) Wait() (Result, error) {
	p.waitOnce.Do(p.reap)
	return p.waitResult, p.waitErr
}

func (p *bufferedExecProcess) Close() error {
	p.closeOnce.Do(func() {
		if p.cmd.Process != nil {
			killAndWait(p.cmd.Process.Pid, func() { _, _ = p.Wait() })
		}
	})
	return nil
}
