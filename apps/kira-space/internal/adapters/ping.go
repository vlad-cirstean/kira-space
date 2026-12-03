package adapters

import (
	"context"
	"errors"
)

// Pinger is the optional liveness check (one cheap round trip), not an Adapter method; it never
// resolves secrets or dials beyond the pool.
type Pinger interface {
	Ping(ctx context.Context) error
}

// PingFailure maps a failed Ping to an Error; a generic query failure becomes CodeEngineDown (no
// answer means down).
func PingFailure(err error) error {
	var ae *Error
	if errors.As(err, &ae) && ae.Code == CodeQuery {
		return New(CodeEngineDown, ae.Message, ae.Cause)
	}
	return err
}
