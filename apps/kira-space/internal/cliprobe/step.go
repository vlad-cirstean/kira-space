package cliprobe

import (
	"context"
	"errors"
	"fmt"
	"time"
)

// Output is a finished spawn.
type Output struct {
	Stdout, Stderr []byte
	ExitCode       int
}

// Fault says how a Step ended.
type Fault int

const (
	FaultNone      Fault = iota
	FaultTimeout         // the step's own deadline passed
	FaultCancelled       // the caller's ctx was cancelled
	FaultStart           // run returned an error
	FaultExit            // non-zero exit
)

// ReasonCancelled is the Reason of a probe whose caller went away.
const ReasonCancelled = "the request was cancelled"

// Step runs run under its own timeout and classifies the end. Order: own timeout, caller
// cancellation (a killed process's error says nothing about the CLI), start error (returned),
// non-zero exit.
func Step(ctx context.Context, timeout time.Duration, run func(context.Context) (Output, error)) (Output, Fault, error) {
	stepCtx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()
	out, err := run(stepCtx)
	switch {
	case errors.Is(stepCtx.Err(), context.DeadlineExceeded) || errors.Is(err, context.DeadlineExceeded):
		return out, FaultTimeout, nil
	case errors.Is(ctx.Err(), context.Canceled):
		return out, FaultCancelled, nil
	case err != nil:
		return out, FaultStart, err
	case out.ExitCode != 0:
		return out, FaultExit, nil
	}
	return out, FaultNone, nil
}

// TimeoutReason is the Reason of a step that outlived d.
func TimeoutReason(what string, d time.Duration) string {
	return fmt.Sprintf("%s did not respond within %ds", what, int(d.Seconds()))
}
