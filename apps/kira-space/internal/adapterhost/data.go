package adapterhost

import (
	"context"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Dispatcher is rpc.ts plus data.ts in Go, one method per DATA_OP. router.go decides nativeness, so every
// method assumes connectionId resolved to a live Go adapter.
type Dispatcher struct {
	host  *Host
	cache *enginecache.Cache
}

// NewDispatcher constructs a Dispatcher over host (the scheduler) and cache (L2/L3).
func NewDispatcher(host *Host, cache *enginecache.Cache) *Dispatcher {
	return &Dispatcher{host: host, cache: cache}
}

func requireLiveAdapter(connectionID string) (adapters.Adapter, error) {
	a, ok := adapters.GetLiveAdapter(connectionID)
	if !ok {
		// E_ENGINE_DOWN, not E_NOT_FOUND: adapters also use E_NOT_FOUND for query-time misses, which must
		// not gate a tab behind "Reconnect & load" (viewOp.ts DISCONNECTED_CODES).
		return nil, adapters.New(adapters.CodeEngineDown, "connection "+connectionID+" has no active adapter", nil)
	}
	return a, nil
}

func decodePath(connectionID, encoded string) (model.NodePath, error) {
	p, err := model.DecodePath(connectionID, encoded)
	if err != nil {
		return model.NodePath{}, adapters.New(adapters.CodeQuery, err.Error(), err)
	}
	return p, nil
}

// Read is data.ts's handleRead: the phase's hot path. A cache hit is not a database operation and
// must not appear in the op log (P1/P2's contract) — it returns before RunOp is ever called.
func (d *Dispatcher) Read(ctx context.Context, req ReadRequestWire) (ReadResponse, error) {
	cacheReq := enginecache.ReadRequest{
		ConnectionID: req.ConnectionID, Path: req.Path, Projection: req.Projection,
		Filter: req.Filter, Sort: req.Sort, PageSize: req.PageSize, Cursor: req.Cursor,
	}
	key, label := enginecache.PageCacheKey(cacheReq)
	if cached, ok := d.cache.ReadPage(key); ok {
		return ReadResponse{Page: cached, Source: "cache"}, nil
	}
	// Captured before the op: StorePageIfCurrent caches the result only if nothing invalidated this target
	// meanwhile (mutation, drop/refresh, reconnect, Clear).
	gen := d.cache.CurrentGeneration(req.ConnectionID, req.Path)

	adapter, err := requireLiveAdapter(req.ConnectionID)
	if err != nil {
		return ReadResponse{}, err
	}
	path, err := decodePath(req.ConnectionID, req.Path)
	if err != nil {
		return ReadResponse{}, err
	}

	p, err := runOp(ctx, d.host, req.ConnectionID, "read", req.OpID, req.TabID, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) (page.Page, error) {
			p, err := adapter.Read(ctx, adapters.ReadRequest{
				Path: path, Projection: req.Projection, Filter: req.Filter, Sort: req.Sort,
				PageSize: req.PageSize, Cursor: req.Cursor,
			}, op)
			if err != nil {
				return nil, err
			}
			op.SetRows(p.Rows())
			return p, nil
		})
	if err != nil {
		return ReadResponse{}, err
	}

	// F6: a page respond() refuses must not sit in the cache and fail every retry.
	if !pageTooLarge(p.Size()) {
		d.cache.StorePageIfCurrent(key, label, cacheReq, p, gen)
	}
	return ReadResponse{Page: p, Source: "server"}, nil
}

// Count is data.ts's handleCount. Refresh ( the renderer's explicit refresh affordance on a stale
// count) bypasses the L3 hit.
func (d *Dispatcher) Count(ctx context.Context, req CountRequestWire) (CountResponse, error) {
	if !req.Refresh {
		if cached, ok := d.cache.Count(req.ConnectionID, req.Path, req.Filter); ok {
			return CountResponse{Value: cached.Value, Exact: cached.Exact, At: cached.At.UnixMilli(), Stale: cached.Stale, Source: "cache"}, nil
		}
	}
	// F4: see Read's own comment above — count queries on large tables are slow, widening the
	// exact race window this guards against.
	gen := d.cache.CurrentGeneration(req.ConnectionID, req.Path)

	adapter, err := requireLiveAdapter(req.ConnectionID)
	if err != nil {
		return CountResponse{}, err
	}
	path, err := decodePath(req.ConnectionID, req.Path)
	if err != nil {
		return CountResponse{}, err
	}

	result, err := runOp(ctx, d.host, req.ConnectionID, "count", req.OpID, req.TabID, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) (adapters.CountResult, error) {
			result, err := adapter.Count(ctx, adapters.CountRequest{Path: path, Filter: req.Filter}, op)
			if err != nil {
				return adapters.CountResult{}, err
			}
			op.SetRows(int(result.Value))
			return result, nil
		})
	if err != nil {
		return CountResponse{}, err
	}

	d.cache.StoreCountIfCurrent(req.ConnectionID, req.Path, req.Filter, result.Value, result.Exact, gen)
	return CountResponse{Value: result.Value, Exact: result.Exact, At: time.Now().UnixMilli(), Stale: false, Source: "server"}, nil
}

// Preview is data.ts's handlePreview: never an op, never touches the server (P5) —
// adapter.Preview renders literal SQL text for display only.
func (d *Dispatcher) Preview(req PreviewRequestWire) (PreviewResponse, error) {
	adapter, err := requireLiveAdapter(req.ConnectionID)
	if err != nil {
		return PreviewResponse{}, err
	}
	path, err := decodePath(req.ConnectionID, req.Path)
	if err != nil {
		return PreviewResponse{}, err
	}
	statements, err := adapter.Preview(model.MutationPlan{Path: path, Ops: req.Ops})
	if err != nil {
		return PreviewResponse{}, err
	}
	return PreviewResponse{Statements: statements}, nil
}

// Mutate is data.ts's handleMutate. InvalidateAfterMutation runs unconditionally: six of eleven adapters
// mutate without a transaction, so a failed plan may still have changed the server.
func (d *Dispatcher) Mutate(ctx context.Context, req MutateRequestWire) (MutateResponse, error) {
	adapter, err := requireLiveAdapter(req.ConnectionID)
	if err != nil {
		return MutateResponse{}, err
	}
	path, err := decodePath(req.ConnectionID, req.Path)
	if err != nil {
		return MutateResponse{}, err
	}

	defer d.cache.InvalidateAfterMutation(req.ConnectionID, req.Path)

	result, err := runOp(ctx, d.host, req.ConnectionID, "mutate", req.OpID, req.TabID, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) (model.MutationResult, error) {
			return adapter.Mutate(ctx, model.MutationPlan{Path: path, Ops: req.Ops}, op)
		})
	if err != nil {
		return MutateResponse{}, err
	}
	return MutateResponse{AffectedRows: result.AffectedRows}, nil
}

// ObjectDownload is handleObjectDownload. "transfer" kind so a large download reads as a file transfer in
// the Operations panel. No cache interaction: it streams to a local file.
func (d *Dispatcher) ObjectDownload(ctx context.Context, req ObjectDownloadRequestWire) (ObjectDownloadResponse, error) {
	adapter, err := requireLiveAdapter(req.ConnectionID)
	if err != nil {
		return ObjectDownloadResponse{}, err
	}
	path, err := decodePath(req.ConnectionID, req.Path)
	if err != nil {
		return ObjectDownloadResponse{}, err
	}

	result, err := runOp(ctx, d.host, req.ConnectionID, "transfer", req.OpID, req.TabID, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) (model.ObjectTransferResult, error) {
			return adapter.DownloadObject(ctx, model.ObjectDownloadRequest{Path: path, DestPath: req.DestPath}, op)
		})
	if err != nil {
		return ObjectDownloadResponse{}, err
	}
	return ObjectDownloadResponse{Bytes: result.Bytes}, nil
}

// Execute is handleExecute: no cache interaction either way; free-form SQL has no known table to
// invalidate.
func (d *Dispatcher) Execute(ctx context.Context, req ExecuteRequestWire) (ExecuteResponse, error) {
	adapter, err := requireLiveAdapter(req.ConnectionID)
	if err != nil {
		return ExecuteResponse{}, err
	}
	return d.executeOn(ctx, adapter, nil, req)
}

// executeOn runs req on adapter; lane is non-nil when adapter is a read lane, so Cancel reaches it.
func (d *Dispatcher) executeOn(ctx context.Context, adapter, lane adapters.Adapter, req ExecuteRequestWire) (ExecuteResponse, error) {
	path, err := decodePath(req.ConnectionID, req.Path)
	if err != nil {
		return ExecuteResponse{}, err
	}

	connID := req.ConnectionID
	spec := OpSpec{ConnectionID: &connID, Kind: "execute", OpID: req.OpID, TabID: req.TabID, Adapter: lane, Timeout: req.StatementTimeout}
	if req.TimeoutByEngine {
		spec.TimeoutGrace = statementTimeoutGrace
	}
	var tx adapters.TxState
	_, value, err := d.host.RunOp(ctx, spec,
		func(ctx context.Context, op *adapters.OpCtx) (any, error) {
			// req.Path is already tabs.ts's encoded string; recorded as-is so a re-run reopens at the same
			// path.
			op.SetPath(req.Path)
			pages, err := adapter.Execute(ctx, model.ConsoleRequest{Path: path, Statements: req.Statements, Cap: req.Cap, ReadOnly: req.ReadOnly, StatementTimeout: req.StatementTimeout, Params: req.Params}, op)
			tx = op.Transaction()
			if err != nil {
				return nil, err
			}
			total := 0
			for _, p := range pages {
				total += p.Rows()
			}
			op.SetRows(total)
			return pages, nil
		})
	if err != nil {
		// The renderer needs the state after a failure too: an error can leave a transaction open.
		if tx != adapters.TxUnknown {
			err = adapters.MergeDetails(err, map[string]any{"inTransaction": tx == adapters.TxOpen})
		}
		return ExecuteResponse{}, err
	}
	return ExecuteResponse{Pages: value.([]page.Page), Transaction: tx}, nil
}

// Invalidate is rpc.ts's DATA_OP.invalidate: 'pages' is the post-mutation reload and keeps the stale count
// mark mutate set; anything else is an explicit Refresh that drops both.
func (d *Dispatcher) Invalidate(req InvalidateRequestWire) {
	if req.Scope == "pages" {
		d.cache.DropPagesOnly(req.ConnectionID, req.Path)
	} else {
		d.cache.DropTarget(req.ConnectionID, req.Path)
	}
}
