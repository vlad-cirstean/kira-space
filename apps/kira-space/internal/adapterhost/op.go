package adapterhost

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// runOp folds host.RunOp and the value.(T) assertion. The caller resolves adapter (requireLiveAdapter stays
// separate: folding it in would reorder it against decodePath) and keeps SetRows, the nil-slice guard and
// cache bookkeeping.
func runOp[T any](ctx context.Context, host *Host, connectionID, kind, opID string, tabID *string, adapter adapters.Adapter,
	call func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) (T, error),
) (T, error) {
	var zero T
	id := connectionID
	_, value, err := host.RunOp(ctx, OpSpec{ConnectionID: &id, Kind: kind, OpID: opID, TabID: tabID},
		func(ctx context.Context, op *adapters.OpCtx) (any, error) {
			return call(ctx, adapter, op)
		})
	if err != nil {
		return zero, err
	}
	return value.(T), nil
}
