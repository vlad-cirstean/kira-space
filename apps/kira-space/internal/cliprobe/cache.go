package cliprobe

import (
	"context"
	"errors"
	"sync"
	"time"
)

// Cache windows of the asymmetric policy: a healthy CLI rarely needs re-checking, while a
// signed-out or broken one is what a user fixes in another terminal and expects noticed soon.
const (
	OKTTL    = 5 * time.Minute
	NotOKTTL = 30 * time.Second
)

// Asymmetric is the TTL func of OKTTL when ok(v), else NotOKTTL.
func Asymmetric[V any](ok func(V) bool) func(V) time.Duration {
	return func(v V) time.Duration {
		if ok(v) {
			return OKTTL
		}
		return NotOKTTL
	}
}

type entry[V any] struct {
	v  V
	at time.Time
}

// Cache holds probe results per key, each trusted for ttl(value).
type Cache[V any] struct {
	clock Clock
	ttl   func(V) time.Duration

	mu sync.Mutex
	m  map[string]entry[V]
}

// NewCache returns an empty Cache; ttl 0 for a value means it is never fresh.
func NewCache[V any](clock Clock, ttl func(V) time.Duration) *Cache[V] {
	return &Cache[V]{clock: clock, ttl: ttl, m: map[string]entry[V]{}}
}

// Get returns key's value while fresh, else runs probe (outside the lock, so probe may re-enter
// the cache) and stores the result. A result is not stored when the caller's own ctx was
// cancelled: the killed probe says nothing about the CLI and would poison every other caller for
// the not-ok TTL. A probe's own sub-timeout is a real signal and is stored.
func (c *Cache[V]) Get(ctx context.Context, key string, probe func(context.Context) V) V {
	c.mu.Lock()
	if e, ok := c.m[key]; ok && c.clock.Now().Sub(e.at) < c.ttl(e.v) {
		c.mu.Unlock()
		return e.v
	}
	c.mu.Unlock()

	v := probe(ctx)
	if errors.Is(ctx.Err(), context.Canceled) {
		return v
	}
	c.mu.Lock()
	c.m[key] = entry[V]{v: v, at: c.clock.Now()}
	c.mu.Unlock()
	return v
}

// Peek returns key's value at any age.
func (c *Cache[V]) Peek(key string) (V, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	e, ok := c.m[key]
	return e.v, ok
}

// Forget drops keys.
func (c *Cache[V]) Forget(keys ...string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	for _, k := range keys {
		delete(c.m, k)
	}
}

// Clear drops every key.
func (c *Cache[V]) Clear() {
	c.mu.Lock()
	defer c.mu.Unlock()
	clear(c.m)
}

// Keys lists keys, of any age, whose value passes keep.
func (c *Cache[V]) Keys(keep func(V) bool) []string {
	c.mu.Lock()
	defer c.mu.Unlock()
	keys := make([]string, 0, len(c.m))
	for k, e := range c.m {
		if keep(e.v) {
			keys = append(keys, k)
		}
	}
	return keys
}
