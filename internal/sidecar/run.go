package sidecar

import (
	"log/slog"
	"os"
	"slices"

	"github.com/kirathecat/kira-studio/internal/boundmethods"
)

// Lifetime is what ends a sidecar and what its end tears down.
type Lifetime struct {
	// Quit closes once the quit handshake finished.
	Quit    <-chan struct{}
	Signals <-chan os.Signal
	// Shutdown is Quitter.Shutdown.
	Shutdown func()
	Services []any
	// Exit tells the shell the backend finished quitting.
	Exit func() error
}

// Await runs a boot step that can wait on the user, before Serve. A quit request, the end of the
// connection or a signal gives up on it: ok is false, the connection is closed, exit told the shell
// that a quit it asked for is done, and err is what broke the connection. The step is left running,
// so the process must end.
func (s *Server) Await(step func(), signals <-chan os.Signal, exit func() error) (ok bool, err error) {
	finished := make(chan struct{})
	go func() {
		defer close(finished)
		step()
	}()
	select {
	case <-finished:
		return true, nil
	case <-s.quitAsked:
		if exit != nil {
			if err := exit(); err != nil {
				slog.Warn("tell the shell to exit", "scope", "lifecycle", "err", err)
			}
		}
	case <-s.done:
	case sig := <-signals:
		slog.Info("signal, shutting down", "scope", "lifecycle", "signal", sig.String())
	}
	err = s.Err()
	s.Close()
	return false, err
}

// Run blocks until the backend quit, the shell left or a signal arrived, then tears down once:
// running calls are cancelled, then Shutdown, then every ServiceShutdown, newest first. It returns
// what broke the connection, nil for none.
func (s *Server) Run(l Lifetime) error {
	quit := false
	select {
	case <-l.Quit:
		quit = true
	case <-s.done:
	case sig := <-l.Signals:
		slog.Info("signal, shutting down", "scope", "lifecycle", "signal", sig.String())
	}
	s.CancelCalls()
	l.Shutdown()
	for _, service := range slices.Backward(l.Services) {
		if sd, ok := service.(boundmethods.Shutdowner); ok {
			if err := sd.ServiceShutdown(); err != nil {
				slog.Warn("service shutdown", "scope", "lifecycle", "err", err)
			}
		}
	}
	if quit && l.Exit != nil {
		if err := l.Exit(); err != nil {
			slog.Warn("tell the shell to exit", "scope", "lifecycle", "err", err)
		}
	}
	err := s.Err()
	s.Close()
	return err
}
