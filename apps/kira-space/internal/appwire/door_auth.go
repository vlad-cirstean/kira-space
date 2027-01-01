package appwire

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// authDoor asks the one authorizer, so the grace window spans the whole app.
type authDoor struct{ w *Wired }

func (d authDoor) Authorize(_ context.Context, a door.AuthorizeArgs) (door.Authorization, error) {
	outcome, err := d.w.authorizer.Authorize(a.Reason, a.Confirmed)
	if err != nil {
		return door.Authorization{}, ipcerr.InternalErr(err)
	}
	switch outcome {
	case localauth.Granted:
		return door.Authorization{Outcome: door.AuthGranted}, nil
	case localauth.Cancelled:
		return door.Authorization{Outcome: door.AuthCancelled}, nil
	}
	return door.Authorization{Outcome: door.AuthUnavailable}, nil
}
