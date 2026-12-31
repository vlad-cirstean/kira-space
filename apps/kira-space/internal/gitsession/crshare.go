package gitsession

import (
	"context"
	"sync"
	"time"
)

// crShared coordinates one registry's change request syncers.
type crShared struct {
	mu   sync.Mutex
	keys map[string]*crKey
}

type crKey struct {
	gate  chan struct{}
	peers map[*RepoEntry]struct{}
	// lastPending spaces pending-checks refreshes across the key's syncers.
	lastPending time.Time
	await       crAwait
}

func newCRShared() *crShared { return &crShared{keys: map[string]*crKey{}} }

func (c *crShared) keyLocked(key string) *crKey {
	k, ok := c.keys[key]
	if !ok {
		k = &crKey{gate: make(chan struct{}, 1), peers: map[*RepoEntry]struct{}{}}
		c.keys[key] = k
	}
	return k
}

func (c *crShared) attach(key string, e *RepoEntry) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.keyLocked(key).peers[e] = struct{}{}
}

func (c *crShared) detach(key string, e *RepoEntry) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if k, ok := c.keys[key]; ok {
		delete(k.peers, e)
	}
}

// find returns the key's state; nil when no syncer attached to it yet.
func (c *crShared) find(key string) *crKey {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.keys[key]
}

// peers lists the entries attached to key, so a change reaches every window.
func (c *crShared) peers(key string) []*RepoEntry {
	c.mu.Lock()
	defer c.mu.Unlock()
	k, ok := c.keys[key]
	if !ok {
		return nil
	}
	out := make([]*RepoEntry, 0, len(k.peers))
	for e := range k.peers {
		out = append(out, e)
	}
	return out
}

// acquire takes the key's gate; ok is false if ctx ended first; the key stays valid until release.
func (c *crShared) acquire(ctx context.Context, key string) (k *crKey, release func(), ok bool) {
	c.mu.Lock()
	k = c.keyLocked(key)
	c.mu.Unlock()
	select {
	case k.gate <- struct{}{}:
		return k, func() { <-k.gate }, true
	case <-ctx.Done():
		return nil, nil, false
	}
}
