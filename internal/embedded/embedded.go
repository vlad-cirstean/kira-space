// Package embedded holds the lifecycle shared by apps that run an optional embedded server.
package embedded

import (
	"log/slog"
	"sync"
)

// Service is the settings-gated start-once/stop-and-clear lifecycle of an embedded server: a
// mutex-guarded instance, a status snapshot built from it, and the boot sequence "read the setting,
// start if enabled, log rather than fail".
type Service[S comparable, ST any] struct {
	Mu     sync.Mutex
	Server S // the zero value (nil, for every S this package uses — a pointer) means "not running"

	StartFn  func(enable bool) (S, error)
	StopFn   func(S)
	StatusFn func(S, error) ST

	lastErr error // last start failure; cleared by a successful start or a stop. Guarded by Mu.
}

func (e *Service[S, ST]) StatusLocked() ST {
	return e.StatusFn(e.Server, e.lastErr)
}

// Status reads the embedded instance's current state — never starts or stops anything.
func (e *Service[S, ST]) Status() ST {
	e.Mu.Lock()
	defer e.Mu.Unlock()
	return e.StatusLocked()
}

// startLocked constructs and starts a new embedded instance if one is not already running. Mu must
// be held by the caller.
func (e *Service[S, ST]) startLocked(enable bool) error {
	var zero S
	if e.Server != zero {
		return nil
	}
	srv, err := e.StartFn(enable)
	if err != nil {
		e.lastErr = err
		return err
	}
	e.lastErr = nil
	e.Server = srv
	return nil
}

// stopLocked stops and drops the embedded instance, if any. Mu must be held by the caller.
func (e *Service[S, ST]) stopLocked() {
	e.lastErr = nil
	var zero S
	if e.Server == zero {
		return
	}
	e.StopFn(e.Server)
	e.Server = zero
}

// StartIfEnabled is the boot-time call: a failure (curl missing, a bind conflict) is logged, never
// fatal. enabledSetting reads the owning service's settings leaf (DbMcp.ServerEnabled).
func (e *Service[S, ST]) StartIfEnabled(scope string, enabledSetting func() (bool, error)) {
	ok, err := enabledSetting()
	if err != nil {
		slog.Warn("read settings at boot", "scope", scope, "err", err)
		return
	}
	if !ok {
		return
	}
	e.Mu.Lock()
	defer e.Mu.Unlock()
	if err := e.startLocked(false); err != nil {
		slog.Warn("start at boot", "scope", scope, "err", err)
	}
}

// stop is main.go's own shutdown call.
func (e *Service[S, ST]) Stop() {
	e.Mu.Lock()
	defer e.Mu.Unlock()
	e.stopLocked()
}

// SetRunning is SetEnabled's mutex-guarded lifecycle step, run after the caller persists and emits
// the settings patch (patch shape and event differ per service): it starts or stops the embedded
// instance and returns the status snapshot.
func (e *Service[S, ST]) SetRunning(enable bool) (ST, error) {
	e.Mu.Lock()
	defer e.Mu.Unlock()
	if enable {
		if err := e.startLocked(true); err != nil {
			return e.StatusLocked(), err
		}
	} else {
		e.stopLocked()
	}
	return e.StatusLocked(), nil
}
