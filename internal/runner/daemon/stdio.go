package daemon

import (
	"context"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/filelock"
)

// Timings of the stdio shim.
const (
	StartTimeout = 10 * time.Second      // wait for a started daemon to listen
	startPoll    = 25 * time.Millisecond // dial retry gap while it starts
	drainGrace   = 2 * time.Second       // after stdin ends, wait for the daemon to hang up
)

// StdioOptions configure RunStdio.
type StdioOptions struct {
	State string // state dir of the daemon to bridge to
	// Start launches a daemon for State when none runs. Nil never starts one.
	Start func() error
}

// RunStdio bridges in and out to the daemon of opts.State, starting one when its lock is free.
// It copies bytes both ways and does no framing: the handshake runs end to end between the
// client on the far side of stdin and stdout and the daemon. Agents live in the daemon, so they
// outlive this process.
func RunStdio(ctx context.Context, opts StdioOptions, in io.Reader, out io.Writer) error {
	conn, err := dialDaemon(ctx, opts)
	if err != nil {
		return err
	}
	defer conn.Close()
	stop := context.AfterFunc(ctx, func() { _ = conn.Close() })
	defer stop()

	toDaemon := make(chan error, 1)
	fromDaemon := make(chan error, 1)
	go func() {
		_, err := io.Copy(conn, in)
		_ = conn.CloseWrite()
		toDaemon <- err
	}()
	go func() {
		_, err := io.Copy(out, conn)
		fromDaemon <- err
	}()
	select {
	case err := <-fromDaemon:
		return ignoreClosed(err)
	case err := <-toDaemon:
		// stdin ended: the far side is gone or done. Let the daemon hang up, but not forever.
		select {
		case <-fromDaemon:
		case <-time.After(drainGrace):
		}
		return ignoreClosed(err)
	}
}

func ignoreClosed(err error) error {
	if errors.Is(err, net.ErrClosed) || errors.Is(err, io.ErrClosedPipe) {
		return nil
	}
	return err
}

// dialDaemon connects to the daemon of opts.State, starting one first when nobody holds its lock.
func dialDaemon(ctx context.Context, opts StdioOptions) (*net.UnixConn, error) {
	if c, err := dialOnce(ctx, opts.State); err == nil {
		return c, nil
	}
	if opts.Start != nil && lockFree(opts.State) {
		if err := opts.Start(); err != nil {
			return nil, fmt.Errorf("start runner daemon: %w", err)
		}
	}
	deadline := time.NewTimer(StartTimeout)
	defer deadline.Stop()
	tick := time.NewTicker(startPoll)
	defer tick.Stop()
	for {
		c, err := dialOnce(ctx, opts.State)
		if err == nil {
			return c, nil
		}
		select {
		case <-ctx.Done():
			return nil, ctx.Err()
		case <-deadline.C:
			return nil, fmt.Errorf("runner daemon not reachable in %s: %w", StartTimeout, err)
		case <-tick.C:
		}
	}
}

func dialOnce(ctx context.Context, state string) (*net.UnixConn, error) {
	var d net.Dialer
	c, err := d.DialContext(ctx, "unix", SockPath(state))
	if err != nil {
		return nil, err
	}
	return c.(*net.UnixConn), nil
}

// lockFree reports whether no daemon holds state's lock. The probe lock is dropped at once.
func lockFree(state string) bool {
	if err := os.MkdirAll(state, 0o700); err != nil {
		return false
	}
	f, ok, err := filelock.TryLock(filepath.Join(state, LockFile))
	if err != nil || !ok {
		return false
	}
	_ = f.Close()
	return true
}

// StartProcess launches `exe daemon --state state` detached from the caller: its own session, no
// stdio, never waited on, so it survives the end of the caller (a `docker exec`, later ssh). A
// second daemon for the same state dir loses the lock and exits.
func StartProcess(exe, state string) error {
	cmd := exec.Command(exe, "daemon", "--state", state)
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	if err := cmd.Start(); err != nil {
		return err
	}
	return cmd.Process.Release()
}
