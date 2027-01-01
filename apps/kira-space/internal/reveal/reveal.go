// Package reveal is the gate before a stored secret is decrypted for display. The core holds the
// OS authentication and its grace window.
package reveal

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
)

// Outcome is Gated's answer; auth and fetch errors stay apart for logging.
type Outcome int

const (
	Revealed Outcome = iota
	Cancelled
	ConfirmationRequired
	AuthError
	FetchError
)

// Gated authorizes, passes a cancelled or unavailable answer through, else fetches. An outcome it
// does not know fetches nothing.
func Gated(ctx context.Context, auth out.Auth, reason string, confirmed bool, fetch func() (*string, error)) (Outcome, *string, error) {
	answer, err := auth.Authorize(ctx, door.AuthorizeArgs{Reason: reason, Confirmed: confirmed})
	if err != nil {
		return AuthError, nil, err
	}
	switch answer.Outcome {
	case door.AuthGranted:
	case door.AuthCancelled:
		return Cancelled, nil, nil
	default:
		return ConfirmationRequired, nil, nil
	}
	value, err := fetch()
	if err != nil {
		return FetchError, nil, err
	}
	return Revealed, value, nil
}
