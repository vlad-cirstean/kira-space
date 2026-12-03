// Package relational holds the connection state and Disconnect body that postgres and mysqlfamily share;
// generic over each engine's ConnSet type.
package relational

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ConnState holds the fields Connect/Disconnect write while ops read them, guarded via adapters.Guarded. S
// is the engine's *ConnSet wrapper.
type ConnState[S any] struct {
	ConnSet         S
	Cfg             *model.ResolvedConnectionConfig
	PrimaryDatabase string
	ReadOnly        bool
}

// Disconnect cancels tracked queries server-side, drains (bounded by ctx), closes the connection set,
// clears state. S is comparable so a zero connSet needs no per-engine nil check.
func Disconnect[S comparable](
	ctx context.Context,
	runningOpIDs []string,
	cancel func(context.Context, string) (bool, error),
	drain func(context.Context),
	connSet S,
	closeAll func(S, context.Context),
	clearConnected func(),
) error {
	for _, opID := range runningOpIDs {
		_, _ = cancel(ctx, opID)
	}
	drain(ctx)
	var zero S
	if connSet != zero {
		closeAll(connSet, ctx)
	}
	clearConnected()
	return nil
}
