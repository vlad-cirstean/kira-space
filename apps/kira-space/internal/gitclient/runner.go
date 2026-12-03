// Package gitclient spawns the user's own `git` binary through os/exec and owns every process this app runs against a repository.
// It does no I/O beyond os/exec and the filesystem and has no Wails dependency; bridge/git.go adapts its types to bound services.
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

// Spec is one git invocation. Args never includes "git" (Runner owns the binary path), and no shell is involved:
// os/exec never interprets Args, so argv injection through a ref name or path is not a concern.
type Spec struct {
	// Dir is the working directory the command runs in: a repository's root or git-dir.
	Dir string
	// Args is the subcommand and its own arguments — e.g. []string{"rev-parse", "--is-bare-repository"}.
	Args []string
	// ReadOnly appends --no-optional-locks: a read never blocks on, or trips, a concurrent write's lock. Never set for a command that writes.
	ReadOnly bool
	// Stdin requests a writable stdin pipe on the returned Process; catfile drives a persistent `cat-file --batch` by writing one revision per line.
	Stdin bool
	// Env is appended after hygieneEnv, so an entry wins a duplicate key; the askpass broker's GIT_ASKPASS/SSH_ASKPASS,
	// SSH_ASKPASS_REQUIRE and session/op tokens use it.
	Env []string
	// OnStderr receives each chunk from the drain goroutine before it joins the bounded buffer Wait reports.
	// Never called after Wait returns; a panic would kill the drain goroutine.
	OnStderr func([]byte)
	// Setsid starts a new session, dropping the controlling terminal: ssh passphrase prompts, gpg pinentry and merge drivers
	// read /dev/tty and would hang Repo.Write (blocking every window's reads). Remote-op and local write spawns set it; reads stay on Setpgid.
	Setsid bool
	// OKExits are exit codes the caller reads as an answer, not a failure (`merge-base
	// --is-ancestor` exiting 1). The op log records them as ok.
	OKExits []int
	// StdoutTail, when above zero, keeps only the last StdoutTail bytes of stdout on the buffered Run path
	// (Result.StdoutTruncated says earlier bytes were dropped). Zero keeps all of it.
	StdoutTail int
	// buffered is Run's private signal to Start: give cmd.Stdout/Stderr a plain io.Writer instead of *Pipe(). Only the Writer form lets
	// WaitDelay force-close the pipe when a grandchild (a hook's `cmd &`) holds the write end; a Pipe reader blocks forever (Go 1.27).
	buffered bool
}

// Result is the raw outcome of one Spec; interpreting Stdout/Stderr is porcelain's job.
type Result struct {
	Stdout   []byte
	Stderr   []byte
	ExitCode int
	// StdoutTruncated says Stdout is the last Spec.StdoutTail bytes of a longer stream.
	StdoutTruncated bool
}

// gracefulStopDelay is the SIGTERM-to-SIGKILL window for the process group; matches
// preconnect/supervisor.go killGrace. A var so runner_test.go can shorten it.
var gracefulStopDelay = 2 * time.Second

// maxStderrBytes/stderrTruncationMarker bound the retained stderr: it is attacker-adjacent (a pre-push hook, a remote's
// message) and lands in error messages. Stdout is never capped here.
const maxStderrBytes = 1 << 20

const stderrTruncationMarker = "\n…[stderr truncated]"

// configOverrides are `-c` options placed first on every spawn:
//   - core.quotepath=false: UTF-8 paths, not octal escapes.
//   - core.precomposeunicode=true: `status` agrees with index and tree.
//   - color.ui=false, color.diff=false: no ANSI (color.diff outranks color.ui and breaks `patch-id`).
//   - log.showSignature=false: no PGP blocks in log records.
//   - i18n.logOutputEncoding=UTF-8: known commit encoding.
//   - diff.suppressBlankEmpty=false: when true a blank context line prints bare, which parseOneHunk rejects.
var configOverrides = []string{
	"-c", "core.quotepath=false",
	"-c", "core.precomposeunicode=true",
	"-c", "color.ui=false",
	"-c", "color.diff=false",
	"-c", "log.showSignature=false",
	"-c", "i18n.logOutputEncoding=UTF-8",
	"-c", "diff.suppressBlankEmpty=false",
}

// hygieneEnv is appended to os.Environ() on every spawn (later entries win):
//   - GIT_TERMINAL_PROMPT=0: no credential prompt.
//   - GIT_OPTIONAL_LOCKS=0: some subcommands honour only the env var.
//   - GIT_PAGER=cat: some plumbing ignores --no-pager.
//   - GIT_EDITOR=true: else `merge --continue` blocks forever.
//   - LC_ALL=C: errors.go classifies stderr by English substring.
var hygieneEnv = []string{
	"GIT_TERMINAL_PROMPT=0",
	"GIT_OPTIONAL_LOCKS=0",
	"GIT_PAGER=cat",
	"GIT_EDITOR=true",
	"LC_ALL=C",
}

// gitRedirectEnvKeys (GIT_DIR, GIT_WORK_TREE, GIT_INDEX_FILE, GIT_OBJECT_DIRECTORY, GIT_COMMON_DIR, GIT_NAMESPACE) retarget a spawn
// away from Spec.Dir when inherited. They are stripped, not emptied: git does not treat an empty GIT_DIR as unset.
var gitRedirectEnvKeys = []string{
	"GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR", "GIT_NAMESPACE",
}

// stripEnvKeys returns base without entries whose KEY is in keys, preserving order.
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

// buildEnv returns one spawn's environment, pure so tests pass their own base. base is stripped of gitRedirectEnvKeys
// before hygieneEnv and extra are appended; extra wins duplicates.
func buildEnv(base []string, extra []string) []string {
	base = stripEnvKeys(base, gitRedirectEnvKeys)
	env := make([]string, 0, len(base)+len(hygieneEnv)+len(extra))
	env = append(env, base...)
	env = append(env, hygieneEnv...)
	env = append(env, extra...)
	return env
}

// buildArgv assembles the git argv: configOverrides first, then --no-pager (a missing pager must never be invoked),
// --no-optional-locks for a read, then the caller's subcommand and arguments.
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

// Process is one running git child. Every method is safe to call from the goroutine that started
// it; Stdout may be read from another.
type Process interface {
	// Stdout is the child's stdout pipe. It reaches EOF once every holder of the write end closes it; a grandchild
	// outliving the child cannot delay that, since Cancel/Close signal the whole process group.
	Stdout() io.ReadCloser
	// Stdin is the child's stdin pipe, nil unless Spec.Stdin was set. Closing it lets a persistent process notice EOF and exit cleanly.
	Stdin() io.WriteCloser
	// Wait blocks until the child has exited and its stderr has been fully drained, then reports the
	// outcome.
	Wait() (Result, error)
	// Close stops the child if it is still running (group SIGTERM, escalating to SIGKILL after
	// gracefulStopDelay), closes Stdout, and waits. Idempotent; safe after Wait.
	Close() error
}

// Runner is the spawn seam. One method, because there is one spawn path: a buffered read is a streaming read
// drained by Run, never a second implementation that could miss part of the hygiene.
type Runner interface {
	Start(ctx context.Context, gitPath string, spec Spec) (Process, error)
}

// Run starts spec, captures output and waits. A function, not a Runner method, so a fake cannot give a buffered path that
// disagrees with its streaming one. err is non-nil only when the process could not be started or reaped; a non-zero exit goes in Result.ExitCode.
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

// killGroup signals pid's whole process group (negative pid), reaching grandchildren (ssh, credential
// helper, hook). A var so a test can observe the SIGKILL escalation.
var killGroup = procgroup.Kill

// killAndWait is Close's shared path: group SIGTERM, armed SIGKILL escalation, wait, disarm. Separate from
// cmd.Cancel's timer, which only covers ctx cancellation.
func killAndWait(pid int, wait func()) {
	_ = killGroup(pid, syscall.SIGTERM)
	escalate := time.AfterFunc(gracefulStopDelay, func() {
		_ = killGroup(pid, syscall.SIGKILL)
	})
	wait()
	escalate.Stop()
}

// execRunner is the one real Runner: os/exec, nothing else.
type execRunner struct{}

// NewExecRunner returns the real, os/exec-backed Runner.
func NewExecRunner() Runner { return execRunner{} }

func (execRunner) Start(ctx context.Context, gitPath string, spec Spec) (Process, error) {
	if spec.Dir != "" {
		if _, err := os.Stat(spec.Dir); errors.Is(err, fs.ErrNotExist) {
			return nil, ErrDirMissing
		}
	}
	cmd := exec.CommandContext(ctx, gitPath, buildArgv(spec)...)
	cmd.Dir = spec.Dir
	cmd.Env = buildEnv(os.Environ(), spec.Env)
	// Every git child gets its own process group, so a group signal reaches what it forked (ssh, git-remote-https, credential helpers).
	if spec.Setsid {
		cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	} else {
		cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	}
	// Group SIGTERM then SIGKILL after gracefulStopDelay, not Process.Kill: WaitDelay reaches only the direct child, so a Stdout
	// reader behind a surviving grandchild needs a group kill. reap stops stopEscalate after Wait, so a late SIGKILL never hits a reused pid.
	stopEscalate := procgroup.GracefulCancel(cmd, gracefulStopDelay, killGroup)

	if spec.buffered {
		return startBuffered(cmd, spec, stopEscalate)
	}
	return startStreaming(cmd, spec, stopEscalate)
}

// startStreaming is Start's non-buffered path: cmd.Stdout/Stderr stay unset and the caller reads *Pipe(), for incremental
// or paused readers (logsession, gitsearch, catfile) that must not buffer all output.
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

// startBuffered is Run's path: cmd.Stdout/Stderr get a plain io.Writer so Go's copy goroutines run and WaitDelay can
// force-close the pipe against a hook's background process, instead of reading a *Pipe() to an EOF that process could hold off forever.
func startBuffered(cmd *exec.Cmd, spec Spec, stopEscalate func()) (Process, error) {
	if spec.Stdin {
		// No caller combines Stdin with the buffered path (catfile always streams): refused rather than silently ignored,
		// so a future caller does not lose its stdin pipe.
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

// tailWriter keeps the last max bytes written. It compacts only when twice full, so a long stream copies
// each byte a bounded number of times.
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

// stderrTee is startBuffered's cmd.Stderr: every Write goes to onStderr (if set), then to dest, matching Spec.OnStderr's guarantee.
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

// boundedWriter retains a capped number of bytes, appending stderrTruncationMarker at the cap and discarding the rest. Not
// concurrency-safe: the stderr-drain goroutine is its only writer and the buffer is read only after it finishes (execProcess.stderrDone).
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

// execProcess is the one real Process. cmd.Wait() runs at most once (waitOnce), so Wait and Close cannot race
// Go's "Wait was already called" panic.
type execProcess struct {
	cmd    *exec.Cmd
	stdout io.ReadCloser
	stdin  io.WriteCloser
	stderr *boundedWriter
	// onStderr tees stderr chunks; nil unless a caller (fetch/push/pull's progress pump) sets it.
	onStderr func([]byte)
	// stopEscalate stops cmd.Cancel's SIGKILL-escalation timer if armed; reap calls it once cmd.Wait confirms the process is gone,
	// so a clean SIGTERM exit never leaves it ticking.
	stopEscalate func()

	stderrDone chan struct{}

	waitOnce   sync.Once
	waitResult Result
	waitErr    error

	closeOnce sync.Once
}

func (p *execProcess) Stdout() io.ReadCloser { return p.stdout }
func (p *execProcess) Stdin() io.WriteCloser { return p.stdin }

// drainStderr reads r in fixed chunks, not io.Copy, so onStderr sees each chunk once before it joins the bounded buffer:
// the tee and the buffer are fed from the same read.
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
	// stderr must be fully drained before Wait reaps the process (as in preconnect/supervisor.go): reaping first can race
	// the drain's last read and truncate the message a classified failure needs.
	<-p.stderrDone
	err := p.cmd.Wait()
	p.stopEscalate()
	if err != nil {
		var exitErr *exec.ExitError
		if errors.As(err, &exitErr) {
			p.waitResult = Result{Stderr: p.stderr.buf.Bytes(), ExitCode: exitErr.ExitCode()}
			return
		}
		// Could not even start, or a genuine reap failure: no exit code to report.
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
		// Closing Stdout first unblocks a concurrent reader regardless of how long the kill takes.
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

// bufferedExecProcess is Run's Process: cmd's copy goroutines capture output, so Stdout/Stdin are placeholders and Wait's
// Result carries everything. waitOnce guards cmd.Wait() so Wait and Close cannot trigger "Wait was already called".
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
	// cmd.ProcessState is set when the direct child exits, before the I/O phase WaitDelay bounds. It covers clean exit, *exec.ExitError
	// and "WaitDelay expired" (a grandchild holding the pipe), which is not a reap failure: output is complete for git's own children.
	if p.cmd.ProcessState != nil {
		p.waitResult = Result{Stdout: p.stdout.Bytes(), Stderr: p.stderr.buf.Bytes(), ExitCode: p.cmd.ProcessState.ExitCode()}
		if p.tail != nil {
			p.waitResult.Stdout, p.waitResult.StdoutTruncated = p.tail.bytes()
		}
		return
	}
	// Could not even start, or a genuine reap failure: no exit code to report.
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
