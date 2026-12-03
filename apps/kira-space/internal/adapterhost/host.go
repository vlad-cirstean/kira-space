// Package adapterhost mirrors src/engine/{scheduler/ops.ts,control.ts,rpc.ts,data.ts}: Router serves every
// connection kind in-process against adapters.
package adapterhost

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/kiratime"
	"runtime/debug"
	"sort"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/notify"
)

// OpSpec is the Go analogue of scheduler/ops.ts's runOp spec parameter. ConnectionID is nil for a
// connection-less op (adapter:test probes a throwaway adapter, never a live one).
type OpSpec struct {
	ConnectionID *string
	Kind         string // a model.OpKind value
	OpID         string
	TabID        *string
	// Incognito is addition: forwarded onto op:start so oplog.DbSource can skip persisting this op
	// at all (Append/Finish) while still emitting the live Operations-panel update — false for
	// every caller but HttpService.Send/GrpcService.Call.
	Incognito bool
	// DelayMs is preconnect only: the configured wait, so the panel can count it down.
	DelayMs int
	// Adapter is the adapter running the op when it is not the connection's live one (a read
	// lane); Cancel then reaches that adapter instead.
	Adapter adapters.Adapter
	// Timeout is the statement timeout (dbmcp, Go-only): zero means none. TimeoutGrace is nonzero
	// when the engine enforces the limit too, so its own typed error wins the race.
	Timeout, TimeoutGrace time.Duration
}

// statementTimeoutGrace is how long the host backstop waits past an engine-enforced limit.
const statementTimeoutGrace = 2 * time.Second

type runningOp struct {
	cancel       context.CancelFunc
	connectionID *string
	kind         string
	source       string
	startedAt    string
	adapter      adapters.Adapter
	// listed is set once op:start is emitted: only then does the op have a panel row.
	listed bool
}

// RunningOp is one started op, as RunningOps lists it.
type RunningOp struct {
	OpID         string
	Kind         string
	Source       string
	StartedAt    string
	ConnectionID *string
}

// eventSub is the lossless delivery queue for one Subscribe()r. deliver appends to an unbounded queue under
// mu and wakes drain; it never blocks or drops. drain is the only goroutine reading the queue or sending on
// ch, and close asks it to finish and close ch once, so a send never races a close.
type eventSub struct {
	ch   chan oplog.DbEvent // consumer-facing; only drain ever sends on or closes this
	wake chan struct{}      // 1-buffered: wakes drain when the queue goes non-empty or closes

	mu     sync.Mutex
	queue  []oplog.DbEvent
	closed bool
}

func newEventSub() *eventSub {
	s := &eventSub{ch: make(chan oplog.DbEvent), wake: make(chan struct{}, 1)}
	go s.drain()
	return s
}

func (s *eventSub) deliver(e oplog.DbEvent) {
	s.mu.Lock()
	if s.closed {
		s.mu.Unlock()
		return
	}
	s.queue = append(s.queue, e)
	s.mu.Unlock()
	s.signal()
}

func (s *eventSub) signal() {
	select {
	case s.wake <- struct{}{}:
	default:
	}
}

// drain sends one event at a time, blocking on ch<-e: this is what makes delivery lossless. After close it
// flushes the queue before closing ch.
func (s *eventSub) drain() {
	for {
		s.mu.Lock()
		if len(s.queue) == 0 {
			closed := s.closed
			s.mu.Unlock()
			if closed {
				close(s.ch)
				return
			}
			<-s.wake
			continue
		}
		e := s.queue[0]
		s.queue = s.queue[1:]
		s.mu.Unlock()
		s.ch <- e
	}
}

func (s *eventSub) close() {
	s.mu.Lock()
	s.closed = true
	s.mu.Unlock()
	s.signal()
}

// Host is the Go analogue of scheduler/ops.ts's module-level running map plus control.ts's handler
// bodies for the five adapter:* ops ( RunOp) — the scheduler and the panic boundary, not the
// per-kind routing decision (router.go).
type Host struct {
	deps  adapters.Deps
	cache *enginecache.Cache

	events notify.Emitter[oplog.DbEvent]

	mu      sync.Mutex
	running map[string]runningOp
	// earlyCancels remembers an op id whose CancelOp arrived before RunOp registered it (the
	// renderer sends Run and Stop as separate bound calls), keyed to its expiry.
	earlyCancels map[string]time.Time
	earlyTTL     time.Duration

	// throttleWait bounds one op's wait for its connection's slot and token (throttleMaxWait).
	throttleWait time.Duration
	throttles    *throttleRegistry
}

const (
	earlyCancelTTL = 5 * time.Second
	// maxEarlyCancels bounds earlyCancels so a misbehaving renderer cannot grow it.
	maxEarlyCancels = 1024
)

// NewHost constructs a Host. cache is used by Connect/Disconnect (disconnecting releases cached pages).
// deps.Log is a bare func field: nil is normalised so callers like test harnesses cannot hit a nil-func
// panic.
func NewHost(deps adapters.Deps, cache *enginecache.Cache) *Host {
	deps = withDefaultLog(deps)
	return &Host{deps: deps, cache: cache, running: make(map[string]runningOp),
		earlyCancels: make(map[string]time.Time), earlyTTL: earlyCancelTTL, throttleWait: throttleMaxWait, throttles: newThrottleRegistry()}
}

// withDefaultLog substitutes a no-op for a nil deps.Log, so nothing downstream needs to nil-check
// it again.
func withDefaultLog(deps adapters.Deps) adapters.Deps {
	if deps.Log == nil {
		deps.Log = func(string, string) {}
	}
	return deps
}

// SetThrottle installs (perSec > 0) or clears (perSec <= 0) connectionID's command rate limit —
// P28 plumbing target, called by Router.SetThrottle.
func (h *Host) SetThrottle(connectionID string, perSec float64) {
	h.throttles.set(connectionID, perSec)
}

type opStartPayload struct {
	OpID         string  `json:"opId"`
	ConnectionID *string `json:"connectionId"`
	TabID        *string `json:"tabId"`
	Kind         string  `json:"kind"`
	StartedAt    string  `json:"startedAt"`
	Incognito    bool    `json:"incognito"`
	DelayMs      int     `json:"delayMs,omitempty"`
	Source       string  `json:"source"`
}

type opEndPayload struct {
	OpID       string  `json:"opId"`
	Status     string  `json:"status"`
	DurationMs int     `json:"durationMs"`
	Rows       *int    `json:"rows"`
	Command    *string `json:"command"`
	Error      *string `json:"error"`
	// Path: see model.DbOpRecord.Path.
	Path *string `json:"path"`
}

// RunOp mirrors runOp: refuse a duplicate op id (it would corrupt the op log key and let Stop cancel the
// wrong query), derive a cancellable context, emit op:start, run fn behind recover(), emit op:end, remove
// from the running map. CancelOp is the explicit cancel path; both cancel the same context.
func (h *Host) RunOp(ctx context.Context, spec OpSpec, fn func(context.Context, *adapters.OpCtx) (any, error)) (string, any, error) {
	opID := spec.OpID
	if opID == "" {
		opID = ids.NewID()
	} else if !ids.IsUUID(opID) {
		return "", nil, errInvalidOpID()
	}

	h.mu.Lock()
	if _, exists := h.running[opID]; exists {
		h.mu.Unlock()
		return "", nil, adapters.New(adapters.CodeQuery, "duplicate operation id: "+opID, nil)
	}
	if expiry, ok := h.earlyCancels[opID]; ok {
		delete(h.earlyCancels, opID)
		if time.Now().Before(expiry) {
			h.mu.Unlock()
			return "", nil, adapters.T(adapters.CodeCancelled, "backend.studio.adapter.cancelledBeforeStart.body", nil, nil)
		}
	}
	derived, cancel := context.WithCancel(ctx)
	h.running[opID] = runningOp{cancel: cancel, connectionID: spec.ConnectionID, kind: spec.Kind, source: OpSourceOf(ctx), adapter: spec.Adapter}
	h.mu.Unlock()
	defer func() {
		h.mu.Lock()
		delete(h.running, opID)
		h.mu.Unlock()
		cancel()
	}()

	// The throttle gate sits after registration (cancellable via CancelOp) but before op:start (durations
	// exclude queue time). Exempt kinds skip it so a misconfigured throttle cannot lock a user out. An op
	// cancelled while queued emits neither op:start nor op:end: it never touched the database.
	releaseSlot := func() {}
	if spec.ConnectionID != nil && !throttleExemptKinds[spec.Kind] {
		gated, release, err := h.admit(derived, *spec.ConnectionID)
		if err != nil {
			return "", nil, err
		}
		derived, releaseSlot = gated, release
	}
	defer releaseSlot()

	startedAt := kiratime.NowISO()
	h.mu.Lock()
	if cur, ok := h.running[opID]; ok {
		cur.startedAt, cur.listed = startedAt, true
		h.running[opID] = cur
	}
	h.mu.Unlock()
	h.emitJSON(oplog.DbEventOpStart, opStartPayload{
		OpID: opID, ConnectionID: spec.ConnectionID, TabID: spec.TabID, Kind: spec.Kind, StartedAt: startedAt,
		Incognito: spec.Incognito, DelayMs: spec.DelayMs, Source: OpSourceOf(ctx),
	})

	op := adapters.NewOpCtx(opID)
	start := time.Now()
	// Armed here, after admit and op:start, so throttle queue wait never counts against the limit.
	var timedOut atomic.Bool
	var timer *time.Timer
	if spec.Timeout > 0 {
		timer = time.AfterFunc(spec.Timeout+spec.TimeoutGrace, func() {
			h.mu.Lock()
			cur, ok := h.running[opID]
			h.mu.Unlock()
			if ok {
				timedOut.Store(true)
				h.stopOp(context.Background(), opID, cur)
			}
		})
	}
	value, err := h.safeRun(derived, op, fn)
	if timer != nil {
		timer.Stop()
	}
	elapsed := time.Since(start)
	durationMs := int(elapsed.Milliseconds())
	releaseSlot() // before op:end so the next queued op is not held by event emission

	var detail *adapters.TimeoutDetail
	switch {
	case err == nil:
	case errors.As(err, &detail):
		if detail.Elapsed == 0 {
			detail.Elapsed = elapsed
		}
	case timedOut.Load():
		err = adapters.StatementTimeout(spec.Timeout, elapsed, err)
		errors.As(err, &detail)
	}

	status := "ok"
	var errMsg *string
	if err != nil {
		status = "error"
		if derived.Err() == context.Canceled && detail == nil {
			status = "cancelled"
		}
		m := err.Error()
		errMsg = &m
	}
	var command *string
	if c := op.Command(); c != "" {
		command = &c
	}
	h.emitJSON(oplog.DbEventOpEnd, opEndPayload{
		OpID: opID, Status: status, DurationMs: durationMs, Rows: op.Rows(), Command: command, Error: errMsg,
		Path: op.Path(),
	})

	return opID, value, err
}

// errInvalidOpID never echoes the id: it is client text that reaches logs and engines.
func errInvalidOpID() error {
	return adapters.T(adapters.CodeQuery, "backend.studio.adapter.invalidOperationId.body", nil, nil)
}

// Cancellable registers opID so CancelOp cancels the returned context, without emitting op events
// (no Operations panel row, no op log). release must be called when the work ends. A duplicate id
// is refused; an earlier Stop for opID returns an already-cancelled context.
func (h *Host) Cancellable(ctx context.Context, opID string) (context.Context, func(), error) {
	if opID != "" && !ids.IsUUID(opID) {
		return nil, nil, errInvalidOpID()
	}
	h.mu.Lock()
	if _, exists := h.running[opID]; exists {
		h.mu.Unlock()
		return nil, nil, adapters.New(adapters.CodeQuery, "duplicate operation id: "+opID, nil)
	}
	derived, cancel := context.WithCancel(ctx)
	if expiry, ok := h.earlyCancels[opID]; ok {
		delete(h.earlyCancels, opID)
		if time.Now().Before(expiry) {
			cancel()
		}
	}
	h.running[opID] = runningOp{cancel: cancel}
	h.mu.Unlock()
	return derived, func() {
		h.mu.Lock()
		delete(h.running, opID)
		h.mu.Unlock()
		cancel()
	}, nil
}

// safeRun is the recover() boundary: a panic inside fn becomes a failed op instead of
// crashing the app. E_INTERNAL deliberately is not one of adapters' eight closed error codes —
// the renderer's classify() already handles an unrecognized code correctly, and adding it
// to the closed set would be a claim that ordinary adapter code can produce it on purpose.
func (h *Host) safeRun(ctx context.Context, op *adapters.OpCtx, fn func(context.Context, *adapters.OpCtx) (any, error)) (value any, err error) {
	defer func() {
		if r := recover(); r != nil {
			h.deps.Log("error", fmt.Sprintf("adapter panic: %v\n%s", r, debug.Stack()))
			// quoteIdent's own NUL-byte guard (postgres/mysqlfamily/sqlite/clickhouse read.go)
			// panics with an *adapters.Error carrying a real code (E_QUERY — a user-input
			// problem, not an internal fault).
			if adapterErr, ok := r.(*adapters.Error); ok {
				err = adapterErr
				return
			}
			err = adapters.Internal(fmt.Sprintf("internal error: %v", r), nil)
		}
	}()
	return fn(ctx, op)
}

func (h *Host) emitJSON(topic string, payload any) {
	body, err := json.Marshal(payload)
	if err != nil {
		return
	}
	h.events.Emit(oplog.DbEvent{Topic: topic, Payload: body})
}

// rememberEarlyCancelLocked records an unknown id for RunOp to refuse; h.mu must be held.
func (h *Host) rememberEarlyCancelLocked(opID string) {
	now := time.Now()
	for id, expiry := range h.earlyCancels {
		if !now.Before(expiry) {
			delete(h.earlyCancels, id)
		}
	}
	if len(h.earlyCancels) >= maxEarlyCancels {
		var oldest string
		var oldestExpiry time.Time
		for id, expiry := range h.earlyCancels {
			if oldest == "" || expiry.Before(oldestExpiry) {
				oldest, oldestExpiry = id, expiry
			}
		}
		delete(h.earlyCancels, oldest)
	}
	h.earlyCancels[opID] = now.Add(h.earlyTTL)
}

// CancelOp mirrors cancelOp: local abort first (unblocks RunOp), then the adapter call kills server-side
// work. Both best-effort: an unknown op id (remembered briefly so a Stop that beats its Run still cancels)
// or a gone adapter is not an error.
func (h *Host) CancelOp(ctx context.Context, opID string) (bool, error) {
	if !ids.IsUUID(opID) {
		return false, nil
	}
	h.mu.Lock()
	op, ok := h.running[opID]
	if !ok {
		h.rememberEarlyCancelLocked(opID)
	}
	h.mu.Unlock()
	if !ok {
		return false, nil
	}
	h.stopOp(ctx, opID, op)
	return true, nil
}

// stopOp is the shared tail of CancelOp and CancelRunning.
func (h *Host) stopOp(ctx context.Context, opID string, op runningOp) {
	op.cancel()
	adapter := op.adapter
	if adapter == nil && op.connectionID != nil {
		adapter, _ = adapters.GetLiveAdapter(*op.connectionID)
	}
	if adapter != nil {
		// F1: a stalled engine must not park the Cancel call forever.
		cancelCtx, stop := context.WithTimeout(ctx, disconnectTimeout)
		_, _ = adapter.Cancel(cancelCtx, opID)
		stop()
	}
}

// RunningOps snapshots ops that have a panel row (op:start emitted), oldest first.
func (h *Host) RunningOps() []RunningOp {
	h.mu.Lock()
	out := make([]RunningOp, 0, len(h.running))
	for id, op := range h.running {
		if op.listed {
			out = append(out, RunningOp{OpID: id, Kind: op.kind, Source: op.source, StartedAt: op.startedAt, ConnectionID: op.connectionID})
		}
	}
	h.mu.Unlock()
	sort.Slice(out, func(i, j int) bool {
		if out[i].StartedAt != out[j].StartedAt {
			return out[i].StartedAt < out[j].StartedAt
		}
		return out[i].OpID < out[j].OpID
	})
	return out
}

// CancelRunning cancels a listed op. Unlike CancelOp, a miss leaves no early-cancel entry, so a
// guessed or stale id cannot poison a later op.
func (h *Host) CancelRunning(ctx context.Context, opID string) (bool, error) {
	h.mu.Lock()
	op, ok := h.running[opID]
	h.mu.Unlock()
	if !ok || !op.listed {
		return false, nil
	}
	h.stopOp(ctx, opID, op)
	return true, nil
}

// CancelOpsForConnection locally cancels every running op of connectionID except exceptOpID, before tearing
// down the old adapter (reconnect or Disconnect): QueryTracker.Drain's Wait is unbounded and
// ConnSet.CloseAll's entry Close takes a mutex in-flight ops hold. Local abort only; adapter-side Cancel
// stays with CancelOp.
func (h *Host) CancelOpsForConnection(connectionID, exceptOpID string) {
	h.mu.Lock()
	var toCancel []context.CancelFunc
	for opID, op := range h.running {
		if opID == exceptOpID || op.connectionID == nil || *op.connectionID != connectionID {
			continue
		}
		toCancel = append(toCancel, op.cancel)
	}
	h.mu.Unlock()
	for _, cancel := range toCancel {
		cancel()
	}
}

// CancelOpsOnAdapter locally cancels every running op that runs on adapter (a read lane).
func (h *Host) CancelOpsOnAdapter(adapter adapters.Adapter) {
	h.mu.Lock()
	var toCancel []context.CancelFunc
	for _, op := range h.running {
		if op.adapter == adapter {
			toCancel = append(toCancel, op.cancel)
		}
	}
	h.mu.Unlock()
	for _, cancel := range toCancel {
		cancel()
	}
}

// Subscribe returns this subscriber's own channel of every op:start/op:end event Host emits, and an
// unsubscribe func — the exact shape oplog.DbEventSource wants, since this Host is oplog's only
// producer now.
func (h *Host) Subscribe() (<-chan oplog.DbEvent, func()) {
	sub := newEventSub()
	unsubscribe := h.events.Subscribe(sub.deliver)
	return sub.ch, func() {
		unsubscribe()
		sub.close()
	}
}

// busyOnPrimary reports whether an op runs on connectionID's live adapter (not a read lane).
func (h *Host) busyOnPrimary(connectionID string) bool {
	h.mu.Lock()
	defer h.mu.Unlock()
	for _, op := range h.running {
		if op.adapter == nil && op.connectionID != nil && *op.connectionID == connectionID {
			return true
		}
	}
	return false
}
