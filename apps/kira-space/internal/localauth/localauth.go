// Package localauth is the reveal gate: front door to OS device-owner authentication (macOS
// LocalAuthentication), used by connections.Service.Reveal before a credential is decrypted for
// display. Decisions live in this untagged file so plain `go test` covers them; evaluate_darwin.go
// and evaluate_other.go are shims.
package localauth

import (
	"log/slog"
	"sync"
	"time"
)

// Outcome is Authorize's "OS authentication satisfied" vocabulary; an evaluate failure is
// Authorize's error.
type Outcome int

const (
	Granted Outcome = iota
	Cancelled
	Unavailable
)

func (o Outcome) String() string {
	switch o {
	case Granted:
		return "granted"
	case Cancelled:
		return "cancelled"
	case Unavailable:
		return "unavailable"
	default:
		return "unknown"
	}
}

// GraceWindow is the fixed, non-sliding period after a successful evaluate() needing no prompt;
// fixed so a session cannot hold one authentication open forever.
const GraceWindow = 5 * time.Minute

// EvaluateFunc is the injected platform OS-auth call; only evaluate_darwin.go's cgo shim is real.
type EvaluateFunc func(reason string) (Outcome, error)

// AvailableFunc reports whether OS authentication can be attempted; checked before every
// evaluate().
type AvailableFunc func() bool

// Authorizer implements the reveal-gate decision table; safe for concurrent use, since two windows'
// Reveal calls can race.
type Authorizer struct {
	now       func() time.Time
	evaluate  EvaluateFunc
	available AvailableFunc

	// evalMu serialises prompts: a second reveal waits, then reuses the grant instead of stacking
	// another OS sheet.
	evalMu sync.Mutex

	mu       sync.Mutex
	deadline time.Time // zero value = no live grant
}

// graceLive requires monotonic and wall clocks to agree: the monotonic clock can stop while the
// machine sleeps (macOS).
func (a *Authorizer) graceLive() bool {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.deadline.IsZero() {
		return false
	}
	now := a.now()
	return now.Before(a.deadline) && now.Round(0).Before(a.deadline.Round(0))
}

// New logs availability once so a weak (in-app-confirm-only) build says so at startup;
// now/evaluate/available are test seams.
func New(now func() time.Time, evaluate EvaluateFunc, available AvailableFunc) *Authorizer {
	avail := available()
	if avail {
		slog.Info("local authentication available", "scope", "localauth")
	} else {
		slog.Warn("local authentication unavailable, reveals fall back to an in-app confirmation", "scope", "localauth")
	}
	return &Authorizer{now: now, evaluate: evaluate, available: available}
}

// Authorize counts confirmed only where available() is false, so a renderer cannot skip a real
// prompt by lying.
func (a *Authorizer) Authorize(reason string, confirmed bool) (Outcome, error) {
	if a.graceLive() {
		return Granted, nil
	}

	if !a.available() {
		if confirmed {
			// the in-app confirm grants this one reveal but records no grace.
			return Granted, nil
		}
		return Unavailable, nil
	}

	a.evalMu.Lock()
	defer a.evalMu.Unlock()
	if a.graceLive() {
		return Granted, nil // a prompt that finished while this call waited
	}

	outcome, err := a.evaluate(reason)
	if err != nil {
		return outcome, err
	}
	if outcome == Granted {
		a.mu.Lock()
		a.deadline = a.now().Add(GraceWindow)
		a.mu.Unlock()
	}
	return outcome, nil
}

// GateOutcome is Gated's vocabulary: Authorize's outcomes plus the fetch's; auth and fetch errors
// stay split for logging.
type GateOutcome int

const (
	GateRevealed GateOutcome = iota
	GateCancelled
	GateConfirmationRequired
	GateAuthError
	GateFetchError
)

// Gated runs the whole gate once: authorize, pass Cancelled/Unavailable through, else fetch.
func Gated(
	authorize func(reason string, confirmed bool) (Outcome, error),
	reason string, confirmed bool,
	fetch func() (*string, error),
) (GateOutcome, *string, error) {
	outcome, err := authorize(reason, confirmed)
	if err != nil {
		return GateAuthError, nil, err
	}
	switch outcome {
	case Cancelled:
		return GateCancelled, nil, nil
	case Unavailable:
		return GateConfirmationRequired, nil, nil
	}

	value, err := fetch()
	if err != nil {
		return GateFetchError, nil, err
	}
	return GateRevealed, value, nil
}
