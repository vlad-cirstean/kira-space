//go:build !darwin || !cgo

package localauth

// evaluate_other.go covers platforms without a LocalAuthentication shim (Linux dev/CI, darwin
// CGO_ENABLED=0, which never ships) and must still type-check.

// Evaluate is this platform's EvaluateFunc, never called: Authorize calls evaluate() only after
// available() answered true, which Available (below) never does.
func Evaluate(reason string) (Outcome, error) {
	return Unavailable, nil
}

// Available is this platform's AvailableFunc.
func Available() bool {
	return false
}
