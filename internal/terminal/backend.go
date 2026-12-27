package terminal

import (
	"errors"
	"log/slog"
	"os"
	"os/exec"
	"syscall"
	"time"

	"github.com/creack/pty"
	"github.com/kirathecat/kira-studio/internal/drainread"
	"github.com/kirathecat/kira-studio/internal/ptyfile"
)

// Backend is the process side of a Session: what spawns, feeds and ends the child. The local PTY
// backend owns the child; a runner backend (apps/kira-space/internal/agentrunner) reaches one a
// kira-runner holds, so the child outlives this process.
type Backend interface {
	// PID is the child's pid, 0 when this process does not know it.
	PID() int
	Write(b []byte) error
	Resize(cols, rows uint16) error
	// Cwd is the child's live working directory, "" when unknown.
	Cwd() string
	// Pump feeds each output chunk to onData, never concurrently, until the child ended and its
	// output drained, then returns its exit. It runs once, on the session's reader goroutine.
	Pump(onData func([]byte)) (code int, err error)
	// Stop ends the child for cause and returns once done closed or the backend gave up. A runner
	// backend detaches on CauseQuit and leaves the child running.
	Stop(cause CloseCause, done <-chan struct{})
}

// CloseTimings are how long Stop waits after the hangup before it kills, and after the kill before
// it gives up; a runner backend uses the same.
func CloseTimings() (grace, killWait time.Duration) { return closeGracePeriod, closeKillWait }

// ptyBackend is a login shell on a PTY this process owns.
type ptyBackend struct {
	id   string
	cwd  string
	cmd  *exec.Cmd
	ptmx *os.File
}

// newShellCmd builds the shell command; a var keeps the process start out of startPTY's body.
var newShellCmd = exec.Command

// startPTY spawns the login shell at p.Cwd.
func startPTY(p OpenParams, shellPath string) (*ptyBackend, error) {
	handleIgnoredSighup()
	argv, env := LaunchSpec(p, shellPath)
	cmd := newShellCmd(argv[0], argv[1:]...)
	cmd.Dir = p.Cwd
	cmd.Env = env
	// Setsid makes the shell a process-group leader so Stop signals the whole group; dash, disown
	// and nohup jobs outlive it.
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}

	ptmx, err := pty.StartWithSize(cmd, &pty.Winsize{Rows: p.Rows, Cols: p.Cols})
	if err != nil {
		return nil, err
	}
	ptmx, err = ptyfile.Pollable(ptmx)
	if err != nil {
		_ = cmd.Process.Kill()
		_ = cmd.Wait()
		return nil, err
	}
	return &ptyBackend{id: p.ID, cwd: p.Cwd, cmd: cmd, ptmx: ptmx}, nil
}

// LaunchSpec is the argv and environment a session runs with: shell as an interactive login shell
// (`-c Command` when set), the process environment plus the session variables plus p.Env. A runner
// backend sends the same spec, so an agent launches identically on either backend.
func LaunchSpec(p OpenParams, shell string) (argv, env []string) {
	argv = []string{shell, "-l", "-i"}
	if p.Command != "" {
		argv = append(argv, "-c", p.Command)
	}
	env = append(os.Environ(), sessionEnv()...)
	return argv, append(env, p.Env...)
}

// HostLaunchSpec is LaunchSpec for a session in a host: shell is a path in the host, and only the
// session variables and p.Env travel, as additions to the host's own base environment. This
// machine's environment never leaves it.
func HostLaunchSpec(p OpenParams, shell string) (argv, addEnv []string) {
	argv = []string{shell, "-l", "-i"}
	if p.Command != "" {
		argv = append(argv, "-c", p.Command)
	}
	return argv, append(sessionEnv(), p.Env...)
}

// LoginShell is the shell a session starts: $SHELL, else the passwd entry, else /bin/sh.
func LoginShell() string { return loginShell() }

func (b *ptyBackend) PID() int { return b.cmd.Process.Pid }

func (b *ptyBackend) Write(p []byte) error {
	_, err := b.ptmx.Write(p)
	return err
}

func (b *ptyBackend) Resize(cols, rows uint16) error {
	return ptyfile.SetSize(b.ptmx, &pty.Winsize{Rows: rows, Cols: cols})
}

// Pump is the one reader goroutine: it feeds onData per chunk and ends on a read error or when a
// closer closes the master. The shell's exit alone never cuts output still buffered behind a slow
// onData; see drainread.
func (b *ptyBackend) Pump(onData func([]byte)) (int, error) {
	var (
		code    int
		waitErr error
	)
	out := drainread.New(b.ptmx, func() { _ = b.ptmx.Close() })
	exited := make(chan struct{})
	go func() {
		code, waitErr = waitExitCode(b.cmd)
		out.Expire(exitDrain)
		close(exited)
	}()

	buf := make([]byte, readBufSize)
	for {
		n, err := out.Read(buf)
		if n > 0 {
			data := make([]byte, n)
			copy(data, buf[:n])
			onData(data)
		}
		if err != nil {
			break
		}
	}

	<-exited
	_ = b.ptmx.Close()
	return code, waitErr
}

func waitExitCode(cmd *exec.Cmd) (int, error) {
	err := cmd.Wait()
	if err == nil {
		return 0, nil
	}
	var exitErr *exec.ExitError
	if errors.As(err, &exitErr) {
		return exitErr.ExitCode(), nil
	}
	return -1, err
}

// Stop: SIGHUP the process group (jobs outside it are not signalled), wait closeGracePeriod,
// SIGKILL, wait closeKillWait, close the master, wait once more, then log and give up. Closing the
// fd first would race the reader into a use-after-close.
func (b *ptyBackend) Stop(_ CloseCause, done <-chan struct{}) {
	pid := b.cmd.Process.Pid
	_ = syscall.Kill(-pid, syscall.SIGHUP)

	select {
	case <-done:
		return
	case <-time.After(closeGracePeriod):
	}

	_ = syscall.Kill(-pid, syscall.SIGKILL)

	select {
	case <-done:
		return
	case <-time.After(closeKillWait):
	}

	// Still not done: the shell survived SIGKILL or the reader is stuck. The master is
	// non-blocking and netpoller-registered, so Close interrupts a pending Read; this wait bounds
	// the rest: a logged leak of one goroutine beats hanging every Close caller.
	_ = b.ptmx.Close()

	select {
	case <-done:
	case <-time.After(closeKillWait):
		slog.Warn("terminal: session did not exit after SIGKILL and ptmx close",
			"scope", "terminal", "id", b.id, "pid", pid)
	}
}
