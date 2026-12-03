package adapterhost

import (
	"context"
	"fmt"
	"math"
	"slices"
	"sync"
	"time"

	"golang.org/x/sync/semaphore"
	"golang.org/x/time/rate"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// throttleMaxWait bounds how long admit will wait for a slot and a token before giving up with
// E_TIMEOUT — a pathological rate/queue-depth combination (e.g. 0.1/s with 50 queued reads) must
// not look like a hung app forever.
const throttleMaxWait = 30 * time.Second

// throttleExemptKinds: a throttle must never lock a user out of connecting, disconnecting or testing its
// own connection. Everything else is gated so a future kind fails closed. Cancel is not an op: stopOp calls
// adapter.Cancel directly, which must reach the op holding the slot or serial mode deadlocks Stop.
var throttleExemptKinds = map[string]bool{
	"connect": true, "disconnect": true, "test": true, "preconnect": true,
}

// connGate is one connection's gate: ops run one at a time (slot, FIFO) and are paced (limiter).
type connGate struct {
	limiter *rate.Limiter
	slot    *semaphore.Weighted
}

// throttleRegistry maps a connection id to its live gate. A dedicated mutex, not Host.mu, so the
// hot running map (touched on every op) never contends with a config write from Service.Update or
// a disconnect's clear.
type throttleRegistry struct {
	mu   sync.RWMutex
	byID map[string]*connGate
}

func newThrottleRegistry() *throttleRegistry {
	return &throttleRegistry{byID: make(map[string]*connGate)}
}

// set installs (perSec > 0) or clears connectionID's gate. Burst is max(1, min(10, round(perSec))): burst 1
// delays the first click after idle; a small burst paces only sustained traffic. A live edit updates the
// limiter in place and keeps the slot, so queue order holds.
func (t *throttleRegistry) set(connectionID string, perSec float64) {
	t.mu.Lock()
	defer t.mu.Unlock()
	if perSec <= 0 {
		delete(t.byID, connectionID)
		return
	}
	burst := min(10, max(1, int(math.Round(perSec))))
	if g, ok := t.byID[connectionID]; ok {
		g.limiter.SetLimit(rate.Limit(perSec))
		g.limiter.SetBurst(burst)
		return
	}
	t.byID[connectionID] = &connGate{limiter: rate.NewLimiter(rate.Limit(perSec), burst), slot: semaphore.NewWeighted(1)}
}

// gateFor returns the live gate for connectionID, or nil when the connection is unthrottled.
func (t *throttleRegistry) gateFor(connectionID string) *connGate {
	t.mu.RLock()
	defer t.mu.RUnlock()
	return t.byID[connectionID]
}

type heldSlotsKey struct{}

// holdsSlot reports whether ctx already runs inside connectionID's slot.
func holdsSlot(ctx context.Context, connectionID string) bool {
	held, _ := ctx.Value(heldSlotsKey{}).([]string)
	return slices.Contains(held, connectionID)
}

func withHeldSlot(ctx context.Context, connectionID string) context.Context {
	held, _ := ctx.Value(heldSlotsKey{}).([]string)
	return context.WithValue(ctx, heldSlotsKey{}, append(slices.Clone(held), connectionID))
}

// admit takes a slot, then a token (so only the op about to run spends one). release frees the slot
// (idempotent); the returned ctx marks the slot held so nested calls skip it instead of deadlocking. One
// timeout bounds both waits: cancel gives E_CANCELLED, expiry E_TIMEOUT.
func (h *Host) admit(ctx context.Context, connectionID string) (context.Context, func(), error) {
	g := h.throttles.gateFor(connectionID)
	if g == nil {
		return ctx, func() {}, nil
	}
	reentrant := holdsSlot(ctx, connectionID)
	waitCtx, cancel := context.WithTimeout(ctx, h.throttleWait)
	defer cancel()

	var stageErr error
	slotTaken := false
	if !reentrant {
		if stageErr = g.slot.Acquire(waitCtx, 1); stageErr != nil {
			return ctx, nil, waitFailure(ctx, "backend.studio.adapter.throttleBusyTimeout.body", h.throttleWait, 0, stageErr)
		}
		slotTaken = true
	}
	if stageErr = g.limiter.Wait(waitCtx); stageErr != nil {
		if slotTaken {
			g.slot.Release(1)
		}
		return ctx, nil, waitFailure(ctx, "backend.studio.adapter.throttleRateTimeout.body", h.throttleWait, float64(g.limiter.Limit()), stageErr)
	}
	if reentrant {
		return ctx, func() {}, nil
	}
	var once sync.Once
	return withHeldSlot(ctx, connectionID), func() { once.Do(func() { g.slot.Release(1) }) }, nil
}

// waitFailure classifies a failed wait: the caller's cancel is E_CANCELLED, anything else
// (deadline, or limiter.Wait refusing a wait that cannot fit the deadline) is E_TIMEOUT.
func waitFailure(ctx context.Context, timeoutKey string, wait time.Duration, perSec float64, cause error) error {
	if ctx.Err() == context.Canceled {
		return adapters.T(adapters.CodeCancelled, "backend.studio.adapter.cancelledWaitingForRateLimit.body", nil, cause)
	}
	params := map[string]string{"seconds": fmt.Sprintf("%.4g", wait.Seconds())}
	if perSec > 0 {
		params["rate"] = fmt.Sprintf("%.4g", perSec)
	}
	return adapters.T(adapters.CodeTimeout, timeoutKey, params, cause)
}
