package enginecache

import (
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// CacheStats is the cache-stats wire payload. The JSON tags are required: without them encoding/json emits "L2Bytes"
// and the renderer's zod parse fails.
type CacheStats struct {
	L2Bytes       int `json:"l2Bytes"`
	L2BudgetBytes int `json:"l2BudgetBytes"`
	L2Entries     int `json:"l2Entries"`
	L2Hits        int `json:"l2Hits"`
	L2Misses      int `json:"l2Misses"`
	L3Entries     int `json:"l3Entries"`
}

func (a CacheStats) equal(b CacheStats) bool { return a == b }

// Cache is L2 (pages) plus L3 (counts) plus the throttled stats-changed notification, built by main.go and held by
// the router; one mutex guards pages, counts and the listener and throttle state together, since the byte LRU has none.
type Cache struct {
	log func(level, message string)

	mu     sync.Mutex
	pages  *pageStore
	counts *countStore
	gen    *generationTracker

	listeners      map[int]func(CacheStats)
	nextListenerID int
	lastEmitted    *CacheStats
	throttled      bool
}

// NewCache constructs a Cache with an initial L2 budget. log receives "warn" for the half-budget refusal; pass nil to discard it.
func NewCache(l2BudgetBytes int, log func(level, message string)) *Cache {
	if log == nil {
		log = func(string, string) {}
	}
	c := &Cache{log: log, listeners: make(map[int]func(CacheStats)), gen: newGenerationTracker()}
	warn := func(msg string) { c.log("warn", msg) }
	c.pages = newPageStore(warn)
	c.counts = newCountStore(warn)
	if l2BudgetBytes > 0 {
		c.pages.configureBudget(l2BudgetBytes)
	}
	return c
}

func (c *Cache) currentStatsLocked() CacheStats {
	ps := c.pages.stats()
	return CacheStats{
		L2Bytes: ps.bytes, L2BudgetBytes: ps.budgetBytes, L2Entries: ps.entries,
		L2Hits: ps.hits, L2Misses: ps.misses, L3Entries: c.counts.entryCount(),
	}
}

// scheduleEmitLocked throttles to at most 1 Hz via time.AfterFunc, not a ticker: a ticker fires while idle, and the
// status bar relies on an idle app posting nothing. Call with c.mu held.
func (c *Cache) scheduleEmitLocked() {
	if c.throttled {
		return
	}
	c.throttled = true
	time.AfterFunc(time.Second, func() {
		c.mu.Lock()
		c.throttled = false
		stats := c.currentStatsLocked()
		changed := c.lastEmitted == nil || !stats.equal(*c.lastEmitted)
		var toNotify []func(CacheStats)
		if changed {
			c.lastEmitted = &stats
			for _, cb := range c.listeners {
				toNotify = append(toNotify, cb)
			}
		}
		c.mu.Unlock()
		for _, cb := range toNotify {
			cb(stats)
		}
	})
}

// Configure sets the L2 page budget.
func (c *Cache) Configure(l2BudgetBytes int) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.pages.configureBudget(l2BudgetBytes)
	c.scheduleEmitLocked()
}

// ReadPage returns the cached page for key. The caller computes key via PageCacheKey(req) once and reuses it for
// StorePage on a miss: a hit costs one map lookup, not a hash plus a lookup.
func (c *Cache) ReadPage(key string) (page.Page, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	p, ok := c.pages.get(key)
	c.scheduleEmitLocked()
	return p, ok
}

// StorePage stores unconditionally, for callers (tests) with no invalidation race; Dispatcher.Read uses StorePageIfCurrent.
func (c *Cache) StorePage(key, label string, req ReadRequest, p page.Page) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.pages.put(key, req, label, p)
	c.scheduleEmitLocked()
}

// CurrentGeneration captures connectionID/path's invalidation generation. Read and Count call it right after a cache
// miss, before the underlying op, and pass the result to the StoreXIfCurrent call.
func (c *Cache) CurrentGeneration(connectionID, path string) GenerationSnapshot {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.gen.snapshot(connectionID, path)
}

// StorePageIfCurrent stores only when gen (from CurrentGeneration before the op was issued) still matches,
// so a miss that raced an invalidation or drop never caches its stale result as fresh.
func (c *Cache) StorePageIfCurrent(key, label string, req ReadRequest, p page.Page, gen GenerationSnapshot) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.gen.snapshot(req.ConnectionID, req.Path) != gen {
		return
	}
	c.pages.put(key, req, label, p)
	c.scheduleEmitLocked()
}

// Count returns the cached count for connectionID, path and filter.
func (c *Cache) Count(connectionID, path string, filter *string) (CountEntry, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.counts.get(connectionID, path, filter)
}

// StoreCount stores unconditionally (see StorePage); Dispatcher.Count uses StoreCountIfCurrent.
func (c *Cache) StoreCount(connectionID, path string, filter *string, value int64, exact bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.counts.put(connectionID, path, filter, value, exact)
	c.scheduleEmitLocked()
}

// StoreCountIfCurrent is StoreCount guarded like StorePageIfCurrent; slow count queries on large tables widen the race window.
func (c *Cache) StoreCountIfCurrent(connectionID, path string, filter *string, value int64, exact bool, gen GenerationSnapshot) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.gen.snapshot(connectionID, path) != gen {
		return
	}
	c.counts.put(connectionID, path, filter, value, exact)
	c.scheduleEmitLocked()
}

// DropTarget drops both pages and counts hard, for an explicit Refresh (DATA_OP.invalidate, scope 'all').
func (c *Cache) DropTarget(connectionID, path string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.pages.dropTarget(connectionID, path)
	c.counts.dropTarget(connectionID, path)
	c.gen.bumpTarget(connectionID, path)
	c.scheduleEmitLocked()
}

// InvalidateAfterMutation drops the target's pages (they may be wrong) but only marks counts stale: the pager keeps
// the last total, greyed, until the user refreshes.
func (c *Cache) InvalidateAfterMutation(connectionID, path string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.pages.dropTarget(connectionID, path)
	c.counts.markTargetStale(connectionID, path)
	c.gen.bumpTarget(connectionID, path)
	c.scheduleEmitLocked()
}

// DropPagesOnly drops pages and keeps the stale count (DATA_OP.invalidate scope 'pages', the post-mutation reload).
func (c *Cache) DropPagesOnly(connectionID, path string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.pages.dropTarget(connectionID, path)
	c.gen.bumpTarget(connectionID, path)
	c.scheduleEmitLocked()
}

// DropConnection drops every cached page and count of a disconnected connection.
func (c *Cache) DropConnection(connectionID string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.pages.dropConnection(connectionID)
	c.counts.dropConnection(connectionID)
	c.gen.bumpConnection(connectionID)
	c.scheduleEmitLocked()
}

// Clear drops every cached page and count.
func (c *Cache) Clear() {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.pages.clear()
	c.counts.clear()
	c.gen.bumpGlobal()
	c.scheduleEmitLocked()
}

// Stats returns the current cache statistics.
func (c *Cache) Stats() CacheStats {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.currentStatsLocked()
}

// OnStatsChanged registers cb and returns its unsubscribe func.
func (c *Cache) OnStatsChanged(cb func(CacheStats)) func() {
	c.mu.Lock()
	id := c.nextListenerID
	c.nextListenerID++
	c.listeners[id] = cb
	c.mu.Unlock()
	return func() {
		c.mu.Lock()
		delete(c.listeners, id)
		c.mu.Unlock()
	}
}
