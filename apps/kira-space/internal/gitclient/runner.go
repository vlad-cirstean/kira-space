// Package gitclient spawns the user's own `git` binary through os/exec — no bundled git, no native
// bindings — and owns every process this app runs against a repository. Zero I/O beyond os/exec and
// the filesystem, zero Wails dependency: bridge/git.go is the thin adapter that turns this
// package's plain Go types into bound-service and stream responses.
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

// Spec is one git invocation, deliberately narrow: Args never includes "git" itself (Runner owns
// the binary path), and there is no shell anywhere in this path — os/exec.CommandContext never
// interprets Args, so argv injection through a malformed ref name or path is structurally not a
// concern here the way it would be if this shelled out through /bin/sh -c.
type Spec struct {
	// Dir is the working directory the command runs in — a repository's root or git-dir,
	// depending on what the caller is asking.
	Dir string
	// Args is the subcommand and its own arguments — e.g. []string{"rev-parse", "--is-bare-repository"}.
	Args []string
	// ReadOnly appends --no-optional-locks: a read that never blocks on — or trips — a concurrent
	// write's lock. Never set for a command that itself writes (a future phase's checkout/reset/
	// stash), which needs the lock.
	ReadOnly bool
	// Stdin requests a writable stdin pipe on the returned Process (the gitclient/catfile is its
	// first caller — a persistent `cat-file --batch[-check]` process is driven by writing one
	// revision per line).
	Stdin bool
	// Env is appended AFTER hygieneEnv, so a spec's own entry wins on a duplicate key — the
	// askpass broker's only caller: GIT_ASKPASS/SSH_ASKPASS, SSH_ASKPASS_REQUIRE and the broker's
	// own session/op tokens.
	Env []string
	// OnStderr receives each chunk from the drain goroutine before it joins the bounded buffer Wait
	// reports: one read, two consumers. Never called after Wait returns. A panic would kill the drain
	// goroutine; gitops' progress pump does not panic.
	OnStderr func([]byte)
	// Setsid starts a new session, dropping the controlling terminal: ssh passphrase prompts, gpg pinentry
	// and merge drivers read /dev/tty and would hang Repo.Write (blocking every window's reads). All
	// remote-op and local write spawns set it; reads stay on Setpgid since they cannot prompt.
	Setsid bool
	// OKExits are exit codes the caller reads as an answer, not a failure (`merge-base
	// --is-ancestor` exiting 1). The op log records them as ok.
	OKExits []int
	// StdoutTail, when above zero, keeps only the last StdoutTail bytes of stdout on the buffered Run path
	// (Result.StdoutTruncated says earlier bytes were dropped). Zero keeps all of it.
	StdoutTail int
	// buffered is Run's private signal to Start: give cmd.Stdout/Stderr a plain io.Writer instead of
	// *Pipe(). Only the Writer form lets WaitDelay force-close the pipe when a grandchild (a hook's `cmd
	// &`) holds the write end; a Pipe reader blocked forever (verified on Go 1.27).
	buffered bool
}

// Result is the raw outcome of one Spec — no interpretation of Stdout/Stderr's bytes at all
// (that is G3's porcelain-parsing job, explicitly out of scope here).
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

// maxStderrBytes/stderrTruncationMarker bound how much of a child's stderr this package retains
// — stderr is attacker-adjacent (a pre-push hook, a remote's message) and lands in an
// error message, so it is capped rather than trusted to be small the way a normal command's stdout
// is not (stdout is never capped here, only stderr).
const maxStderrBytes = 1 << 20

const stderrTruncationMarker = "\n…[stderr truncated]"

// configOverrides are `-c` options placed first on every spawn:
//   - core.quotepath=false: UTF-8 paths, not octal escapes.
//   - core.precomposeunicode=true: names from `readdir` precompose, so `status` agrees with index and tree;
// safe on every platform.
//   - color.ui=false and color.diff=false: no ANSI in parsed output (color.diff outranks color.ui and would
// break `patch-id`).
//   - log.showSignature=false: no PGP blocks in log records.
//   - i18n.logOutputEncoding=UTF-8: known commit encoding.
//   - diff.suppressBlankEmpty=false: when true (verified on 2.43) a blank context line prints bare, which
// parseOneHunk rejects.
var configOverrides = []string{
	"-c", "core.quotepath=false",
	"-c", "core.precomposeunicode=true", // G27 D3
	"-c", "color.ui=false",
	"-c", "color.diff=false",
	"-c", "log.showSignature=false",
	"-c", "i18n.logOutputEncoding=UTF-8",
	"-c", "diff.suppressBlankEmpty=false",
}

// hygieneEnv is appended to os.Environ() on every spawn (later entries win):
//   - GIT_TERMINAL_PROMPT=0: no credential prompt.
//   - GIT_OPTIONAL_LOCKS=0: some subcommands honour only the env var, not --no-optional-locks
// (Spec.ReadOnly).
//   - GIT_PAGER=cat: some plumbing ignores --no-pager.
//   - GIT_EDITOR=true: otherwise `merge --continue` blocks forever leaving MERGE_HEAD.
//   - LC_ALL=C: errors.go classifies stderr by English substring.
var hygieneEnv = []string{
	"GIT_TERMINAL_PROMPT=0",
	"GIT_OPTIONAL_LOCKS=0",
	"GIT_PAGER=cat",
	"GIT_EDITOR=true",
	"LC_ALL=C",
}

// gitRedirectEnvKeys retarget a spawn away from Spec.Dir when inherited (GIT_DIR, GIT_WORK_TREE,
// GIT_INDEX_FILE, GIT_OBJECT_DIRECTORY, GIT_COMMON_DIR, GIT_NAMESPACE). Stripped, not emptied: git does not
// treat an empty GIT_DIR as unset.
var gitRedirectEnvKeys = []string{
	"GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR", "GIT_NAMESPACE",
}

// stripEnvKeys returns base with every "KEY=value" entry whose KEY is in keys removed, preserving
// the relative order of everything else.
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

// buildEnv returns one spawn's environment from base, pure so tests pass their own. base is stripped of
// gitRedirectEnvKeys before hygieneEnv and extra are appended; extra wins duplicates (the askpass broker's
// GIT_ASKPASS/SSH_ASKPASS tokens).
func buildEnv(base []string, extra []string) []string {
	base = stripEnvKeys(base, gitRedirectEnvKeys)
	env := make([]string, 0, len(base)+len(hygieneEnv)+len(extra))
	env = append(env, base...)
	env = append(env, hygieneEnv...)
	env = append(env, extra...)
	return env
}

// buildArgv assembles the full argument list passed to the git binary: configOverrides always
// come first, then --no-pager (always — a pager that doesn't exist must never be invoked),
// --no-optional-locks for a read, then the caller's own subcommand and arguments.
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
	// Stdout is the child's stdout pipe. It reaches EOF once every process holding the write end
	// closes it — which, because the child runs in its own process group and Cancel/Close signal
	// that whole group, is not delayed forever by a grandchild that outlives the direct child.
	Stdout() io.ReadCloser
	// Stdin is the child's stdin pipe — nil unless Spec.Stdin was set. Closing it (or the caller's
	// own Close) is what lets a persistent process (git's own read loop) notice EOF and exit
	// cleanly; a caller that never sets Spec.Stdin never needs to look at this at all.
	Stdin() io.WriteCloser
	// Wait blocks until the child has exited and its stderr has been fully drained, then reports
	// the outcome. Result.Stdout is always nil: the caller owns that pipe. Calling Wait without
	// having read Stdout to EOF can block until the child's own write blocks and the context or
	// Close intervenes — the same constraint upstream's GitRead.done documents.
	Wait() (Result, error)
	// Close stops the child if it is still running (group SIGTERM, escalating to SIGKILL after
	// gracefulStopDelay), closes Stdout, and waits. Idempotent; safe after Wait.
	Close() error
}

// Runner is the spawn seam. One method, because there is exactly one spawn path (a buffered read
// is a streaming read drained immediately by Run, below, never a second implementation that could
// be missing part of the hygiene above).
type Runner interface {
	Start(ctx context.Context, gitPath string, spec Spec) (Process, error)
}

// Run starts spec, captures output and waits. A function, not a Runner method, so a fake cannot give a
// buffered path that disagrees with its streaming one. err is non-nil only when the process could not be
// started or reaped; non-zero exit goes in Result.ExitCode.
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
	// Every git child gets its own process group, so a group signal reaches whatever it forked (git
	// fetch/push spawn ssh, git-remote-https, credential helpers).
	if spec.Setsid {
		cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	} else {
		cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	}
	// Replaces the default immediate Process.Kill with group SIGTERM, then group SIGKILL after
	// gracefulStopDelay: WaitDelay reaches only the direct child, so a Stdout reader behind a surviving
	// grandchild needs a group kill. execProcess.reap stops stopEscalate after Wait, else a clean group
	// leaves a live goroutine and a late SIGKILL could hit a reused pid. No lock needed: Wait blocks until
	// Cancel finishes.
	stopEscalate := procgroup.GracefulCancel(cmd, gracefulStopDelay, killGroup)

	if spec.buffered {
		return startBuffered(cmd, spec, stopEscalate)
	}
	return startStreaming(cmd, spec, stopEscalate)
}

// startStreaming is Start's own non-buffered path: cmd.Stdout/cmd.Stderr are left unset and the
// caller reads through *Pipe() instead, for a genuinely incremental/paused reader (logsession,
// gitsearch, catfile) that must not buffer a whole command's output in memory up front.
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

// startBuffered is Run's own path: cmd.Stdout/cmd.Stderr get a plain io.Writer directly, so Go's
// own internal copy goroutines run — and WaitDelay can force-close ITS OWN pipe against a hook's
// background process still holding the write end open, once the direct child has exited — instead
// of this package reading a *Pipe() to an EOF that process could hold off forever.
func startBuffered(cmd *exec.Cmd, spec Spec, stopEscalate func()) (Process, error) {
	if spec.Stdin {
		// No caller combines Stdin with the buffered (Run) path today (catfile, the one Spec.Stdin
		// user, always streams via Start directly) — refused rather than silently ignored, so a
		// future caller does not quietly lose its stdin pipe.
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

// stderrTee is startBuffered's own cmd.Stderr: every Write is handed to onStderr (if set), then to
// dest — the same order and "before it's appended to the bounded buffer" guarantee Spec.OnStderr's
// own doc comment promises.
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

// boundedWriter caps how many bytes it retains, appending stderrTruncationMarker once the cap is
// reached and silently discarding the rest. Not safe for concurrent use — the stderr-drain
// goroutine is its only writer, and its buffer is only ever read after that goroutine has finished
// (execProcess.stderrDone), so no lock is needed.
type boundedWriter struct {
	buf bytes.Buffer
	max int
}

func (w *boundedWriter) Write(p []byte) (int, error) {
	n := len(p)
	remaining := w.max - w.buf.Len()
	switch {
	case remaining <= 0:
		// Already at (or past) the cap from an earlier write — the marker was appended then;
		// nothing more to do.
	case len(p) > remaining:
		w.buf.Write(p[:remaining])
		w.buf.WriteString(stderrTruncationMarker)
	default:
		w.buf.Write(p)
	}
	return n, nil
}

// execProcess is the one real Process. cmd.Wait() is called at most once, guarded by waitOnce, so
// Process.Wait and Process.Close (both of which need the child reaped) can never race Go's own
// "Wait was already called" panic path.
type execProcess struct {
	cmd    *exec.Cmd
	stdout io.ReadCloser
	stdin  io.WriteCloser
	stderr *boundedWriter
	// onStderr is G7 tee — nil for every caller before this phase (fetch/push/pull's progress
	// pump is the first).
	onStderr func([]byte)
	// stopEscalate stops cmd.Cancel's own SIGKILL-escalation timer, if one was ever armed — called
	// from reap, below, once cmd.Wait has confirmed the process is gone, so a clean SIGTERM exit
	// never leaves that timer ticking uselessly toward a SIGKILL nothing needs.
	stopEscalate func()

	stderrDone chan struct{}

	waitOnce   sync.Once
	waitResult Result
	waitErr    error

	closeOnce sync.Once
}

func (p *execProcess) Stdout() io.ReadCloser { return p.stdout }
func (p *execProcess) Stdin() io.WriteCloser { return p.stdin }

// drainStderr reads r in fixed chunks rather than io.Copy so onStderr sees each chunk exactly once,
// before it is appended to the bounded buffer — the tee and the buffer can never disagree about
// what stderr contained, because they are fed from the same read.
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
	// stderr must be fully drained before Wait reaps the process (internal/preconnect/
	// supervisor.go's own ordering) — reaping first can race the drain goroutine's last read and
	// truncate the message a classified failure needs.
	<-p.stderrDone
	err := p.cmd.Wait()
	p.stopEscalate()
	if err != nil {
		var exitErr *exec.ExitError
		if errors.As(err, &exitErr) {
			p.waitResult = Result{Stderr: p.stderr.buf.Bytes(), ExitCode: exitErr.ExitCode()}
			return
		}
		// Could not even start, or a genuine reap failure — no exit code to report.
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
		// Closing Stdout first unblocks a concurrent reader immediately, independent of how long
		// the kill below takes to land.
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

// bufferedExecProcess is Run's Process: cmd's own copy goroutines capture output, so Stdout/Stdin are
// placeholders and Wait's Result carries everything. waitOnce guards cmd.Wait() so Wait and Close cannot
// trigger "Wait was already called".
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
	// cmd.ProcessState is set when the direct child exits, before the I/O phase WaitDelay bounds. It covers
	// clean exit, *exec.ExitError and "WaitDelay expired" (grandchild holding the pipe): the last is not a
	// reap failure, since output is complete for git's own children.
	if p.cmd.ProcessState != nil {
		p.waitResult = Result{Stdout: p.stdout.Bytes(), Stderr: p.stderr.buf.Bytes(), ExitCode: p.cmd.ProcessState.ExitCode()}
		if p.tail != nil {
			p.waitResult.Stdout, p.waitResult.StdoutTruncated = p.tail.bytes()
		}
		return
	}
	// Could not even start, or a genuine reap failure — no exit code to report.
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
