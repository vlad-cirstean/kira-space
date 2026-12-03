package gitsession

import (
	"sync"
	"time"
)

// entryMetaTTL bounds reuse of rarely changing repo facts (remotes, origin HEAD, config); outside
// edits show up after at most this long.
const entryMetaTTL = 30 * time.Second

type metaItem struct {
	val any
	at  time.Time
}

// entryMeta caches small per-entry git reads; writes through the entry drop it whole; failed reads
// are never stored.
type entryMeta struct {
	mu    sync.Mutex
	items map[string]metaItem
	now   func() time.Time
}

func newEntryMeta() *entryMeta {
	return &entryMeta{items: map[string]metaItem{}, now: time.Now}
}

func (m *entryMeta) drop() {
	m.mu.Lock()
	clear(m.items)
	m.mu.Unlock()
}

// metaGet returns the fresh cached value for key, else load's result, cached only on success;
// concurrent misses may each load once.
func metaGet[T any](m *entryMeta, key string, load func() (T, error)) (T, error) {
	m.mu.Lock()
	if it, ok := m.items[key]; ok && m.now().Sub(it.at) < entryMetaTTL {
		m.mu.Unlock()
		return it.val.(T), nil
	}
	m.mu.Unlock()
	v, err := load()
	if err != nil {
		var zero T
		return zero, err
	}
	m.mu.Lock()
	m.items[key] = metaItem{val: v, at: m.now()}
	m.mu.Unlock()
	return v, nil
}
