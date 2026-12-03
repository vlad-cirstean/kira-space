package adapterhost

import (
	"context"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Dispatcher serves one method per data op; router.go decides nativeness, so each assumes a live Go
// adapter.
type Dispatcher struct {
	host  *Host
	cache *enginecache.Cache
}

// NewDispatcher constructs a Dispatcher over host (the scheduler) and cache.
func NewDispatcher(host *Host, cache *enginecache.Cache) *Dispatcher {
	return &Dispatcher{host: host, cache: cache}
}

func requireLiveAdapter(connectionID string) (adapters.Adapter, error) {
	a, ok := adapters.GetLiveAdapter(connectionID)
	if !ok {
		// E_ENGINE_DOWN, not E_NOT_FOUND: query-time misses use that and must not show "Reconnect &
		// load".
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

// Read is the hot path; a cache hit is no database operation, so it returns before RunOp.
func (d *Dispatcher) Read(ctx context.Context, req ReadRequestWire) (ReadResponse, error) {
	cacheReq := enginecache.ReadRequest{
		ConnectionID: req.ConnectionID, Path: req.Path, Projection: req.Projection,
		Filter: req.Filter, Sort: req.Sort, PageSize: req.PageSize, Cursor: req.Cursor,
	}
	key, label := enginecache.PageCacheKey(cacheReq)
	if cached, ok := d.cache.ReadPage(key); ok {
		return ReadResponse{Page: cached, Source: "cache"}, nil
	}
	// Captured before the op: StorePageIfCurrent caches only if nothing invalidated this target
	// meanwhile.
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

	// a page respond() refuses must not sit in the cache and fail every retry.
	if !pageTooLarge(p.Size()) {
		d.cache.StorePageIfCurrent(key, label, cacheReq, p, gen)
	}
	return ReadResponse{Page: p, Source: "server"}, nil
}

// Count: Refresh (the explicit refresh on a stale count) bypasses the L3 hit.
func (d *Dispatcher) Count(ctx context.Context, req CountRequestWire) (CountResponse, error) {
	if !req.Refresh {
		if cached, ok := d.cache.Count(req.ConnectionID, req.Path, req.Filter); ok {
			return CountResponse{Value: cached.Value, Exact: cached.Exact, At: cached.At.UnixMilli(), Stale: cached.Stale, Source: "cache"}, nil
		}
	}
	// See Read: slow counts on large tables widen the race window this guards.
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

// Preview is never an op and never touches the server; adapter.Preview renders literal SQL for
// display.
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

// Mutate always invalidates after: six of eleven adapters lack transactions, so a failed plan may
// still write.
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

// ObjectDownload is handleObjectDownload; kind "transfer" shows large downloads as file transfers,
// bypassing the cache.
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

// Execute has no cache interaction: free-form SQL has no known table to invalidate.
func (d *Dispatcher) Execute(ctx context.Context, req ExecuteRequestWire) (ExecuteResponse, error) {
	adapter, err := requireLiveAdapter(req.ConnectionID)
	if err != nil {
		return ExecuteResponse{}, err
	}
	return d.executeOn(ctx, adapter, nil, req)
}

// executeOn runs req on adapter; a non-nil lane lets Cancel reach a read lane.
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
			// req.Path is the tabs' encoded string, recorded as is so a re-run reopens there.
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
		// The renderer needs state after a failure too: an error can leave a transaction open.
		if tx != adapters.TxUnknown {
			err = adapters.MergeDetails(err, map[string]any{"inTransaction": tx == adapters.TxOpen})
		}
		return ExecuteResponse{}, err
	}
	return ExecuteResponse{Pages: value.([]page.Page), Transaction: tx}, nil
}

// Invalidate: 'pages' is the post-mutation reload, keeping the stale count mark; anything else
// drops both.
func (d *Dispatcher) Invalidate(req InvalidateRequestWire) {
	if req.Scope == "pages" {
		d.cache.DropPagesOnly(req.ConnectionID, req.Path)
	} else {
		d.cache.DropTarget(req.ConnectionID, req.Path)
	}
}
