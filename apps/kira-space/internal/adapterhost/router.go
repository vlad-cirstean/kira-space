package adapterhost

import (
	"context"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Router is the concrete type that satisfies connections.Backend, tree.Backend and bridge.Canceller
// structurally — one type, three small consumer-declared interfaces. Every kind has been served
// in-process (ten of ten), so the Node engine child this Router used to forward non-native kinds to
// is gone — there is no more routing decision to make, only the native path.
type Router struct {
	deps       adapters.Deps
	host       *Host
	dispatcher *Dispatcher
	cache      *enginecache.Cache

	// teardown serializes the check-and-swap (takeLiveAdapterForTeardown) per connection id so a reconnect
	// and a Disconnect cannot both tear down one adapter. Held only across that step, never across
	// Disconnect or RunOp (up to disconnectTimeout).
	teardown *keyedMutex

	// connects tracks per-id Connect activity so a slow Disconnect can tell a newer connection
	// started while it ran, guarded by teardown.lock.
	connects map[string]*connectState

	// lanes holds the DB MCP read lanes and the resolved config each was derived from (readlane.go).
	lanes *readLanes
}

// connectState: epoch bumps when a Connect begins and ends; active counts Connects in flight.
type connectState struct {
	epoch  uint64
	active int
}

// NewRouter constructs a Router. deps.Log is normalised before either Router or Host stores its own
// copy, so both always see a callable Log.
func NewRouter(deps adapters.Deps, cache *enginecache.Cache) *Router {
	deps = withDefaultLog(deps)
	host := NewHost(deps, cache)
	return &Router{deps: deps, host: host, dispatcher: NewDispatcher(host, cache), cache: cache, teardown: newKeyedMutex(), connects: make(map[string]*connectState), lanes: newReadLanes()}
}

// keyedMutex is a per-key mutex, used by Router to serialize the check-and-swap step per
// connection id. Its own map only ever grows (one entry per connection id ever seen), the same
// trade-off throttleRegistry already makes — bounded by how many connections this app's user has,
// never unboundedly many.
type keyedMutex struct {
	mu    sync.Mutex
	locks map[string]*sync.Mutex
}

func newKeyedMutex() *keyedMutex { return &keyedMutex{locks: make(map[string]*sync.Mutex)} }

// lock acquires key's own mutex, minting one on first use, and returns the matching unlock func.
func (k *keyedMutex) lock(key string) func() {
	k.mu.Lock()
	l, ok := k.locks[key]
	if !ok {
		l = &sync.Mutex{}
		k.locks[key] = l
	}
	k.mu.Unlock()
	l.Lock()
	return l.Unlock
}

// disconnectTimeout bounds an old adapter's Disconnect on top of the caller's ctx: Drain and CloseAll are
// unbounded under context.Background, so a dead-network retransmit or an op holding the entry mutex could
// hang a reconnect for minutes. CancelOpsForConnection unblocks the common case; this is the backstop.
const disconnectTimeout = 10 * time.Second

// takeLiveAdapterForTeardown wins exclusive teardown of connectionID's registered adapter and removes it
// from the registry. Serialized so a concurrent reconnect and Disconnect cannot capture the same instance;
// the loser gets ok=false.
func (r *Router) takeLiveAdapterForTeardown(connectionID string) (adapters.Adapter, bool) {
	adapter, _, ok := r.takeLiveAdapterWithEpoch(connectionID)
	return adapter, ok
}

// takeLiveAdapterWithEpoch is takeLiveAdapterForTeardown plus the connect epoch at the moment of
// winning, for Disconnect's newer-connection check.
func (r *Router) takeLiveAdapterWithEpoch(connectionID string) (adapters.Adapter, uint64, bool) {
	unlock := r.teardown.lock(connectionID)
	defer unlock()
	existing, ok := adapters.GetLiveAdapter(connectionID)
	if !ok {
		return nil, 0, false
	}
	if !adapters.DeleteLiveAdapterIf(connectionID, existing) {
		// Raced: another caller already won (and removed) this exact adapter between the Get above
		// and here, or has since installed a different one — not ours to tear down either way.
		return nil, 0, false
	}
	return existing, r.connectStateLocked(connectionID).epoch, true
}

func (r *Router) connectStateLocked(connectionID string) *connectState {
	st, ok := r.connects[connectionID]
	if !ok {
		st = &connectState{}
		r.connects[connectionID] = st
	}
	return st
}

// beginConnect marks a Connect in flight and returns its end func.
func (r *Router) beginConnect(connectionID string) func() {
	unlock := r.teardown.lock(connectionID)
	st := r.connectStateLocked(connectionID)
	st.epoch++
	st.active++
	unlock()
	return func() {
		unlock := r.teardown.lock(connectionID)
		defer unlock()
		st.epoch++
		st.active--
	}
}

// supersededSince reports whether a Connect began, ran or ended after epoch was read, or is running
// now: the old session's cleanup must not touch the newer one's state.
func (r *Router) supersededSince(connectionID string, epoch uint64) bool {
	unlock := r.teardown.lock(connectionID)
	defer unlock()
	st := r.connectStateLocked(connectionID)
	return st.epoch != epoch || st.active > 0
}

// disconnectAdapter runs Disconnect inside RunOp (kind "disconnect"): op-logged, cancellable from the
// Operations panel, bounded by ctx plus disconnectTimeout. The caller must already own teardown.
func (r *Router) disconnectAdapter(ctx context.Context, connectionID string, adapter adapters.Adapter) {
	bounded, cancel := context.WithTimeout(ctx, disconnectTimeout)
	defer cancel()
	id := connectionID
	if _, _, err := r.host.RunOp(bounded, OpSpec{ConnectionID: &id, Kind: "disconnect"},
		func(ctx context.Context, op *adapters.OpCtx) (any, error) {
			return nil, adapter.Disconnect(ctx)
		}); err != nil {
		r.deps.Log("warn", "disconnecting the old adapter for "+connectionID+" failed: "+err.Error())
	}
}

// Host returns the router's own scheduler, for callers that need to Subscribe to op:start/op:end
// (oplog.New, main.go — ) or push cache config to the same Cache the router's Backend methods
// use.
func (r *Router) Host() *Host { return r.host }

// SetThrottle delegates to the host's own registry — P28 connections.Backend method, called on
// connect and on a live edit (connections/service.go), and cleared in Disconnect below.
func (r *Router) SetThrottle(connectionID string, perSec float64) {
	r.host.SetThrottle(connectionID, perSec)
}

// PushCacheConfig pushes engine-relevant settings (today: the L2 cache byte budget) into the
// Go-native cache this router's Dispatcher reads.
func (r *Router) PushCacheConfig(settings model.Settings) {
	r.cache.Configure(settings.Cache.L2BudgetMb * 1024 * 1024)
}

// ---- connections.Backend ----

// Connect is the Go analogue of control.ts's handleConnect.
func (r *Router) Connect(ctx context.Context, cfg model.ResolvedConnectionConfig) (connections.ConnectResult, error) {
	// A reconnect is a disconnect plus connect. Cancel ops running on the live adapter first so its
	// Disconnect does not wait out the unbounded Drain/CloseAll. Safe when nothing is live.
	r.host.CancelOpsForConnection(cfg.ID, "")
	r.CloseReadLane(ctx, cfg.ID)
	defer r.beginConnect(cfg.ID)()
	// Compare-and-delete teardown: a concurrent Disconnect (not serialized against Connect) cannot delete
	// the adapter this call installs, nor can this teardown delete one Disconnect replaced.
	if existing, ok := r.takeLiveAdapterForTeardown(cfg.ID); ok {
		// F3: drop before the slow teardown so cache hits stop serving a dying session.
		r.cache.DropConnection(cfg.ID)
		r.lanes.forgetConfig(cfg.ID)
		r.CloseReadLane(ctx, cfg.ID)
		r.disconnectAdapter(ctx, cfg.ID, existing)
		// Mirrors Disconnect's DropConnection: a reconnect racing ahead of onPreconnectExit's async
		// Disconnect lands here, and without it the old connection's L2 pages and L3 counts are served
		// stale. Gated on winning teardown.
		r.cache.DropConnection(cfg.ID)
	}
	adapter, err := adapters.CreateAdapter(cfg.Kind, r.deps)
	if err != nil {
		return connections.ConnectResult{}, err
	}

	id := cfg.ID
	_, value, err := r.host.RunOp(ctx, OpSpec{ConnectionID: &id, Kind: "connect"},
		func(ctx context.Context, op *adapters.OpCtx) (any, error) {
			return adapter.Connect(ctx, cfg, op)
		})
	if err != nil {
		// The engine disconnects an adapter it created on every path (failed probe, aborted connect) or the
		// driver leaks. Never registered live, so nothing to race; still bounded, on top of ctx.
		boundedCleanup, cancelCleanup := context.WithTimeout(context.Background(), disconnectTimeout)
		_ = adapter.Disconnect(boundedCleanup)
		cancelCleanup()
		return connections.ConnectResult{}, err
	}
	r.lanes.setConfig(cfg)
	adapters.SetLiveAdapter(cfg.ID, adapter)
	info := value.(adapters.ConnectInfo)
	return connections.ConnectResult{ServerVersion: info.ServerVersion, Caps: adapter.Caps()}, nil
}

// Test is control.ts's handleTest: a throwaway adapter, never registered live, connected and
// unconditionally disconnected.
func (r *Router) Test(ctx context.Context, cfg model.ResolvedConnectionConfig) (string, error) {
	adapter, err := adapters.CreateAdapter(cfg.Kind, r.deps)
	if err != nil {
		return "", err
	}
	// Unconditional, so a failed probe is cleaned up the same as a successful one. The same fixed
	// upper bound as Connect's own failed-probe cleanup — this adapter was never registered live
	// either, so context.Background() is still the right base (a cancelled caller ctx must not skip
	// real cleanup of a probe connection), just no longer unbounded.
	defer func() {
		boundedCleanup, cancelCleanup := context.WithTimeout(context.Background(), disconnectTimeout)
		defer cancelCleanup()
		_ = adapter.Disconnect(boundedCleanup)
	}()

	_, value, err := r.host.RunOp(ctx, OpSpec{Kind: "test"},
		func(ctx context.Context, op *adapters.OpCtx) (any, error) {
			return adapter.Connect(ctx, cfg, op)
		})
	if err != nil {
		return "", err
	}
	return value.(adapters.ConnectInfo).ServerVersion, nil
}

// RunPreconnect is connections.Backend's pre-connect hook: run (the script's startup wait) executes
// as a `preconnect` op whose command is the script text, so the Operations panel lists it with a
// timer and can cancel it.
func (r *Router) RunPreconnect(ctx context.Context, connectionID *string, command string, delay time.Duration, run func(context.Context) error) error {
	_, _, err := r.host.RunOp(ctx, OpSpec{ConnectionID: connectionID, Kind: "preconnect", DelayMs: int(delay.Milliseconds())},
		func(ctx context.Context, op *adapters.OpCtx) (any, error) {
			op.SetCommand(command)
			return nil, run(ctx)
		})
	return err
}

// Disconnect covers all three fire-and-forget call sites (onPreconnectExit, Remove, Disconnect —
// the count settled on three connections.Backend methods, not four).
func (r *Router) Disconnect(ctx context.Context, connectionID string) error {
	// F1: see Connect's reconnect branch for why this runs first.
	r.host.CancelOpsForConnection(connectionID, "")
	r.CloseReadLane(ctx, connectionID)
	// Compare-and-delete: a bare get+delete lets a racing reconnect's newer adapter be removed (leaking it
	// while the UI says connected and ops fail E_ENGINE_DOWN). ok is false when nothing was live or a racer
	// won; fire-and-forget Disconnect then has nothing to do.
	adapter, epoch, ok := r.takeLiveAdapterWithEpoch(connectionID)
	if !ok {
		return nil
	}
	// F3: drop before the slow teardown so cache hits stop serving a dying session.
	r.cache.DropConnection(connectionID)
	r.CloseReadLane(ctx, connectionID)
	// Always attempted below, even on disconnectAdapter's own internal error (it only logs) —
	// this call already exclusively owns tearing this adapter down by the time we reach here, so
	// there is no error path left that could skip the cache/throttle cleanup a partial-then-return
	// used to risk.
	r.disconnectAdapter(ctx, connectionID, adapter)
	// F2: a Connect that ran meanwhile owns the throttle and cache now.
	if r.supersededSince(connectionID, epoch) {
		return nil
	}
	r.lanes.forgetConfig(connectionID)
	// Disconnecting releases the connection's driver state; its pages already dropped above.
	r.host.SetThrottle(connectionID, 0)
	return nil
}

// ---- tree.Backend ----

func (r *Router) Children(ctx context.Context, connectionID string, path model.NodePath) (adapters.TreeChildren, error) {
	adapter, err := requireLiveAdapter(connectionID)
	if err != nil {
		return adapters.TreeChildren{}, err
	}
	children, err := runOp(ctx, r.host, connectionID, "children", "", nil, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) (adapters.TreeChildren, error) {
			result, err := adapter.Children(ctx, path, op)
			if err != nil {
				return adapters.TreeChildren{}, err
			}
			op.SetRows(len(result.Nodes))
			return result, nil
		})
	if err != nil {
		return adapters.TreeChildren{}, err
	}
	// Same nil-slice hazard as Describe/Definition: an empty `var nodes []model.TreeNode` marshals as null,
	// but Children() must answer a leaf with [] (tree.ts and filterTree.ts treat null as not loaded or
	// crash).
	if children.Nodes == nil {
		children.Nodes = []model.TreeNode{}
	}
	return children, nil
}

func (r *Router) Describe(ctx context.Context, connectionID string, path model.NodePath, tabID *string) (model.ObjectMeta, error) {
	adapter, err := requireLiveAdapter(connectionID)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	return runOp(ctx, r.host, connectionID, "describe", "", tabID, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) (model.ObjectMeta, error) {
			meta, err := adapter.Describe(ctx, path, op)
			if err != nil {
				return model.ObjectMeta{}, err
			}
			// Native adapters build their list fields (e.g. ReferencedBy) as `var x []T` and leave
			// them nil when empty, which json.Marshal renders as `null` — a cached result gets this
			// normalization for free from tree/service.go's own JSON round trip through the cache,
			// but a live Describe result never passes through there, so it needs it here.
			model.ValidateObjectMeta(&meta)
			op.SetRows(len(meta.Columns))
			return meta, nil
		})
}

func (r *Router) Definition(ctx context.Context, connectionID string, path model.NodePath, tabID *string) (model.ObjectDefinition, error) {
	adapter, err := requireLiveAdapter(connectionID)
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	return runOp(ctx, r.host, connectionID, "definition", "", tabID, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) (model.ObjectDefinition, error) {
			def, err := adapter.Definition(ctx, path, op)
			if err != nil {
				return model.ObjectDefinition{}, err
			}
			// Same nil-slice-over-the-wire hazard as Describe above, for Notes/Constraints/
			// Sections.
			model.ValidateObjectDefinition(&def)
			op.SetRows(len(def.Statements))
			return def, nil
		})
}

// SchemaColumns is P22c / schema-wide sibling of Describe.
func (r *Router) SchemaColumns(ctx context.Context, connectionID string, path model.NodePath) ([]model.RelationColumns, error) {
	adapter, err := requireLiveAdapter(connectionID)
	if err != nil {
		return nil, err
	}
	relations, err := runOp(ctx, r.host, connectionID, "schemaColumns", "", nil, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) ([]model.RelationColumns, error) {
			relations, err := adapter.SchemaColumns(ctx, path, op)
			if err != nil {
				return nil, err
			}
			total := 0
			for i := range relations {
				// Same nil-slice-over-the-wire hazard Describe/Definition already guard against.
				if relations[i].Columns == nil {
					relations[i].Columns = []model.ColumnMeta{}
				}
				total += len(relations[i].Columns)
			}
			op.SetRows(total)
			return relations, nil
		})
	if err != nil {
		return nil, err
	}
	if relations == nil {
		relations = []model.RelationColumns{}
	}
	return relations, nil
}

// KeyTypes is tree.Backend method — mirrors SchemaColumns' shape, uncached (tree/ service.go's
// own KeyTypes never reads/writes the metadata cache, see its doc comment).
func (r *Router) KeyTypes(ctx context.Context, connectionID string, paths []model.NodePath) ([]string, error) {
	adapter, err := requireLiveAdapter(connectionID)
	if err != nil {
		return nil, err
	}
	types, err := runOp(ctx, r.host, connectionID, "keyTypes", "", nil, adapter,
		func(ctx context.Context, adapter adapters.Adapter, op *adapters.OpCtx) ([]string, error) {
			types, err := adapter.KeyTypes(ctx, paths, op)
			if err != nil {
				return nil, err
			}
			op.SetRows(len(types))
			return types, nil
		})
	if err != nil {
		return nil, err
	}
	if types == nil {
		types = []string{}
	}
	return types, nil
}

// ---- dbmcp.QueryRunner ----

// Execute forwards to the dispatcher's own Execute — the in-process peer of dataframe.go's
// "data:execute" case, which the console's own run() calls through. internal/dbmcp's run_query
// tool is this seam's other caller: same throttling, op-logging, cancellation,
// panic recovery and each adapter's own read-only wrap, nothing re-implemented.
func (r *Router) Execute(ctx context.Context, req ExecuteRequestWire) (ExecuteResponse, error) {
	return r.dispatcher.Execute(ctx, req)
}

// ClassifyStatement answers what one console statement would do on connectionID's live adapter —
// dbmcp's own permission gate. Deliberately outside RunOp: the Execute it gates is the op that
// belongs in the op-log. A classifier that reaches the server (redis fetches COMMAND and COMMAND
// INFO on a cache miss) still takes the connection's throttle turn, so it cannot bypass the gate.
func (r *Router) ClassifyStatement(ctx context.Context, connectionID, statement string) (adapters.OpClass, error) {
	adapter, err := requireLiveAdapter(connectionID)
	if err != nil {
		return adapters.ClassUnknown, err
	}
	classifier, ok := adapter.(adapters.StatementClassifier)
	if !ok {
		return adapters.ClassUnknown, nil
	}
	if remote, ok := adapter.(adapters.RemoteClassifier); ok && remote.ClassifiesRemotely() {
		gated, release, err := r.host.admit(ctx, connectionID)
		if err != nil {
			return adapters.ClassUnknown, err
		}
		defer release()
		ctx = gated
	}
	return classifier.ClassifyStatement(ctx, statement)
}

// RedactStatement returns statement as the connection's adapter would keep it in an audit trail.
// ok is false when the connection has no live adapter or its kind has no redactor.
func (r *Router) RedactStatement(connectionID, statement string) (string, bool) {
	adapter, err := requireLiveAdapter(connectionID)
	if err != nil {
		return "", false
	}
	redactor, ok := adapter.(adapters.StatementRedactor)
	if !ok {
		return "", false
	}
	return redactor.RedactStatement(statement)
}

// ---- bridge.Canceller ----

// Cancel asks the in-process scheduler — the only place an op can be running now that Phase 4
// deleted the Node engine child it used to fall back to.
func (r *Router) Cancel(ctx context.Context, opID string) (bool, error) {
	return r.host.CancelOp(ctx, opID)
}

// RunningOps lists started ops (see Host.RunningOps).
func (r *Router) RunningOps() []RunningOp { return r.host.RunningOps() }

// CancelRunning cancels a started op without early-cancel memory (see Host.CancelRunning).
func (r *Router) CancelRunning(ctx context.Context, opID string) (bool, error) {
	return r.host.CancelRunning(ctx, opID)
}
