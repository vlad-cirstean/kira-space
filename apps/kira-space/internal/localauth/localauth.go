// Package localauth is the reveal gate: the front door to OS device-owner authentication (macOS
// LocalAuthentication.framework, Touch ID with system-password fallback), used by
// connections.Service.Reveal before a saved credential is decrypted for display.
//
// Every decision lives in this untagged file, so a plain `go test` on Linux covers the whole gate.
// evaluate_darwin.go and evaluate_other.go are logic-free shims answering whether OS auth can run now and
// whether it just succeeded.
package localauth

import (
	"log/slog"
	"sync"
	"time"
)

// Outcome is Authorize's vocabulary for "OS authentication was satisfied", narrower than
// connections.RevealResult's four: "confirmation-required" is Reveal's own synthesis, and an evaluate
// failure comes back as Authorize's error, since only Reveal (on the OS-auth-available branch) must tell
// "the prompt errored" from Cancelled.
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

// GraceWindow is the fixed, non-sliding period after a successful evaluate() in which a reveal needs no
// prompt. Fixed so a long editing session cannot hold one authentication open forever. The real risk is a
// prompt storm per dialog open (A, reveal, close; B, reveal; A again: three prompts in thirty seconds), the
// friction that gets a security feature disabled.
const GraceWindow = 5 * time.Minute

// EvaluateFunc is the injected platform OS-auth call, keeping Authorize's decision table platform-free (the
// seam secrets.probe uses). Only evaluate_darwin.go's cgo shim is real; evaluate_other.go's is never
// called, since evaluate runs only when available() is true.
type EvaluateFunc func(reason string) (Outcome, error)

// AvailableFunc reports whether OS authentication can be attempted at all on this build and this
// machine — checked before every evaluate() call so Authorize never attempts a prompt on a
// platform, or a Mac with neither biometry nor a login password, that cannot honour it.
type AvailableFunc func() bool

// Authorizer implements whole reveal-gate decision table. Safe for concurrent use — Wails
// bound-service calls each run on their own goroutine (never the main thread), so two windows'
// Reveal calls can race here for real.
type Authorizer struct {
	now       func() time.Time
	evaluate  EvaluateFunc
	available AvailableFunc

	// evalMu serialises prompts: a second reveal arriving while one prompt is up waits, then
	// reuses its grant instead of stacking another OS sheet.
	evalMu sync.Mutex

	mu       sync.Mutex
	deadline time.Time // zero value = no live grant
}

// graceLive reports whether a grant is still inside GraceWindow. It requires both the monotonic
// and the wall clock to agree: Go's monotonic clock can stop while the machine sleeps (macOS), so
// monotonic alone would let a grant outlive its window across a lid-close.
func (a *Authorizer) graceLive() bool {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.deadline.IsZero() {
		return false
	}
	now := a.now()
	return now.Before(a.deadline) && now.Round(0).Before(a.deadline.Round(0))
}

// New constructs an Authorizer and logs its availability once, like secrets.New, so a build on the weak
// (Unavailable, in-app-confirm-only) path says so at startup. now/evaluate/available are injected for
// tests; main.go passes time.Now and the platform Evaluate/Available.
func New(now func() time.Time, evaluate EvaluateFunc, available AvailableFunc) *Authorizer {
	avail := available()
	if avail {
		slog.Info("local authentication available", "scope", "localauth")
	} else {
		slog.Warn("local authentication unavailable, reveals fall back to an in-app confirmation", "scope", "localauth")
	}
	return &Authorizer{now: now, evaluate: evaluate, available: available}
}

// Authorize is the table, one reveal request at a time. confirmed is honoured only on the
// branch where available() is false (mirrors the comment on bridge.ConnectionsRevealArgs.Confirmed)
// — on a machine where LocalAuthentication works, this argument cannot influence the
// result, so a renderer cannot skip a real prompt by lying about having already shown one.
func (a *Authorizer) Authorize(reason string, confirmed bool) (Outcome, error) {
	if a.graceLive() {
		return Granted, nil
	}

	if !a.available() {
		if confirmed {
			// the in-app confirm is a deliberate-action gate, not an authentication — it grants
			// this one reveal but records no grace, unlike a real evaluate success.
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

// GateOutcome is Gated's vocabulary: Authorize's three outcomes plus the fetch call's, split into
// GateAuthError and GateFetchError because connections.Service.Reveal and apivars.Service.reveal log
// different messages for them (each maps it to its own four-outcome RevealResult).
type GateOutcome int

const (
	GateRevealed GateOutcome = iota
	GateCancelled
	GateConfirmationRequired
	GateAuthError
	GateFetchError
)

// Gated runs the whole reveal gate once: authorize(reason, confirmed), pass Cancelled/ Unavailable
// straight through, otherwise call fetch and report its own error separately from an Authorize
// error.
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
