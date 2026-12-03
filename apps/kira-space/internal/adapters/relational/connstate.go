// Package relational holds the shape postgres and mysqlfamily's own adapter.go files are otherwise
// byte-identical over: their connection state and the Disconnect body built around it.
// Each engine's own ConnSet type differs (postgres.ConnSet vs mysqlfamily.ConnSet), so ConnState
// and Disconnect stay generic over it rather than this package importing either engine.
package relational

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ConnState is every field Connect/Disconnect write concurrently with an in-flight op reading them
// — guarded together via adapters.Guarded in each engine's own Adapter. S is that engine's own
// *ConnSet wrapper type.
type ConnState[S any] struct {
	ConnSet         S
	Cfg             *model.ResolvedConnectionConfig
	PrimaryDatabase string
	ReadOnly        bool
}

// Disconnect is postgres and mysqlfamily's shared Disconnect body: cancel every query still tracked
// as running, server-side, before drain (nothing else stops a still-running query's goroutine from
// touching the connection, and drain's wait is bounded by ctx so the longest query cannot block
// this call), then close the connection set if open, then clear the connection state. S is
// comparable so a zero (not-yet-connected) connSet is distinguishable from a real one without
// per-engine nil checks; both engines' ConnSet is a pointer.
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
