package model

import "fmt"

// ValidationError marks a caller-input failure, so a bridge answers E_BAD_REQUEST for it and
// E_INTERNAL otherwise.
type ValidationError struct{ Msg string }

func (e *ValidationError) Error() string { return e.Msg }

// Invalid builds a ValidationError from a format string.
func Invalid(format string, args ...any) error {
	return &ValidationError{Msg: fmt.Sprintf(format, args...)}
}

// Bounds of the expensive-query row threshold, shared by the app setting and per-connection
// override.
const (
	ExplainThresholdRowsMin = 1_000
	ExplainThresholdRowsMax = 1_000_000_000
)
