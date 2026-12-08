// Package pack moves git's pack protocol over byte streams: a half-closable stream type, a relay
// that keeps both directions open until each ends, and a service process (git upload-pack,
// receive-pack) as one such stream. Stdlib and procgroup only, so runner and desktop share it.
package pack

import (
	"context"
	"errors"
	"io"
	"net"
	"os/exec"
	"sync"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/procgroup"
)

// HalfCloser is a byte stream whose write side closes alone: smux streams, unix conns and Service.
// Git's stateful protocol needs it, since the client ends its request while the answer still flows.
type HalfCloser interface {
	io.ReadWriteCloser
	CloseWrite() error
}

// Relay copies a to b and b to a. An end of input on one side half-closes the other, so a tail
// crosses both ways. It returns when both directions ended. b is the side that finishes the
// exchange (the git service): once b stops sending, a gets grace to finish before it is closed, so
// a client that never hangs up cannot pin the relay. ctx ending closes both. Neither side is
// closed on return.
func Relay(ctx context.Context, a, b HalfCloser, grace time.Duration) error {
	var (
		wg   sync.WaitGroup
		mu   sync.Mutex
		errs []error
	)
	note := func(err error) {
		if err != nil && !benign(err) {
			mu.Lock()
			errs = append(errs, err)
			mu.Unlock()
		}
	}
	stopCtx := context.AfterFunc(ctx, func() { _ = a.Close(); _ = b.Close() })
	defer stopCtx()

	bDone := make(chan struct{})
	wg.Add(2)
	go func() {
		defer wg.Done()
		_, err := io.Copy(b, a)
		note(err)
		note(b.CloseWrite())
	}()
	go func() {
		defer wg.Done()
		defer close(bDone)
		_, err := io.Copy(a, b)
		note(err)
		note(a.CloseWrite())
	}()
	if grace > 0 {
		go func() {
			select {
			case <-bDone:
				t := time.NewTimer(grace)
				defer t.Stop()
				select {
				case <-t.C:
					_ = a.Close()
				case <-ctx.Done():
				}
			case <-ctx.Done():
			}
		}()
	}
	wg.Wait()
	if err := ctx.Err(); err != nil {
		return err
	}
	return errors.Join(errs...)
}

// benign is an error that only says a stream already ended.
func benign(err error) bool {
	return errors.Is(err, io.EOF) || errors.Is(err, io.ErrClosedPipe) || errors.Is(err, syscall.EPIPE) ||
		errors.Is(err, io.ErrUnexpectedEOF) || errors.Is(err, net.ErrClosed)
}

// Service is a running process seen as one half-closable stream: Write feeds its stdin, Read
// drains its stdout, CloseWrite ends stdin.
type Service struct {
	cmd  *exec.Cmd
	in   io.WriteCloser
	out  io.ReadCloser
	stop func()
}

// Start runs argv in its own session. stderr (may be nil) receives the process's diagnostics. A
// cancelled ctx stops it with SIGTERM, then SIGKILL after grace.
func Start(ctx context.Context, argv, env []string, dir string, stderr io.Writer, grace time.Duration) (*Service, error) {
	cmd := exec.CommandContext(ctx, argv[0], argv[1:]...)
	cmd.Env, cmd.Dir, cmd.Stderr = env, dir, stderr
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	stop := procgroup.GracefulCancel(cmd, grace, procgroup.Kill)
	in, err := cmd.StdinPipe()
	if err != nil {
		return nil, err
	}
	out, err := cmd.StdoutPipe()
	if err != nil {
		return nil, err
	}
	if err := cmd.Start(); err != nil {
		return nil, err
	}
	return &Service{cmd: cmd, in: in, out: out, stop: stop}, nil
}

func (s *Service) Read(p []byte) (int, error)  { return s.out.Read(p) }
func (s *Service) Write(p []byte) (int, error) { return s.in.Write(p) }
func (s *Service) CloseWrite() error           { return s.in.Close() }

// Close ends stdin and stops the process group. Wait still reports its exit.
func (s *Service) Close() error {
	_ = s.in.Close()
	_ = procgroup.Kill(s.cmd.Process.Pid, syscall.SIGTERM)
	return nil
}

// Wait reaps the process after Read returned EOF and returns its exit error, nil on status 0.
func (s *Service) Wait() error {
	err := s.cmd.Wait()
	s.stop()
	return err
}
