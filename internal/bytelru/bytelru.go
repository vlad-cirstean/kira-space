// Package bytelru is a byte-budgeted LRU cache; the owner's mutex guards it.
package bytelru

import (
	"container/list"
	"time"
)

// Options sets the budget and the oversize policy.
type Options[K comparable, M any] struct {
	Budget int64
	// MaxShare makes Set refuse an entry over Budget/MaxShare bytes without evicting anything; 0
	// never refuses.
	MaxShare int64
	// KeepNewest stops eviction from dropping the entry just set, so a lone entry may exceed
	// Budget.
	KeepNewest bool
	// OnRefuse runs for each refused Set.
	OnRefuse func(key K, bytes, budget int64, meta M)
}

// Entry is one row of an Entries snapshot.
type Entry[K comparable, V, M any] struct {
	Key   K
	Value V
	Bytes int64
	At    time.Time
	Meta  M
}

// LRU is a map plus container/list, unsynchronized.
type LRU[K comparable, V, M any] struct {
	o     Options[K, M]
	total int64
	order *list.List // front = oldest, back = newest
	items map[K]*list.Element
}

// New returns an empty LRU.
func New[K comparable, V, M any](o Options[K, M]) *LRU[K, V, M] {
	return &LRU[K, V, M]{o: o, order: list.New(), items: make(map[K]*list.Element)}
}

func (l *LRU[K, V, M]) Bytes() int64  { return l.total }
func (l *LRU[K, V, M]) Size() int     { return len(l.items) }
func (l *LRU[K, V, M]) Budget() int64 { return l.o.Budget }

// SetBudget sets the byte budget and evicts down to it at once.
func (l *LRU[K, V, M]) SetBudget(bytes int64) {
	l.o.Budget = bytes
	l.evict()
}

// Get returns the value for key; a hit moves the entry to the newest end.
func (l *LRU[K, V, M]) Get(key K) (V, bool) {
	el, ok := l.items[key]
	if !ok {
		var zero V
		return zero, false
	}
	l.order.MoveToBack(el)
	return el.Value.(*Entry[K, V, M]).Value, true
}

// Set stores the entry at the newest end, then evicts to budget; a re-set replaces the old entry
// and stamps a new At. It returns false when MaxShare refuses the entry.
func (l *LRU[K, V, M]) Set(key K, v V, bytes int64, meta M) bool {
	if l.o.MaxShare > 0 && bytes > l.o.Budget/l.o.MaxShare {
		if l.o.OnRefuse != nil {
			l.o.OnRefuse(key, bytes, l.o.Budget, meta)
		}
		return false
	}
	l.Delete(key)
	l.items[key] = l.order.PushBack(&Entry[K, V, M]{Key: key, Value: v, Bytes: bytes, At: time.Now(), Meta: meta})
	l.total += bytes
	l.evict()
	return true
}

// Update replaces an existing entry's value and size in place, keeping its At and eviction
// position.
func (l *LRU[K, V, M]) Update(key K, v V, bytes int64) bool {
	el, ok := l.items[key]
	if !ok {
		return false
	}
	e := el.Value.(*Entry[K, V, M])
	l.total += bytes - e.Bytes
	e.Value, e.Bytes = v, bytes
	l.evict()
	return true
}

// Delete removes key and reports whether it existed.
func (l *LRU[K, V, M]) Delete(key K) bool {
	el, ok := l.items[key]
	if !ok {
		return false
	}
	l.remove(el)
	return true
}

// DeleteWhere removes every entry whose meta satisfies pred and returns the count.
func (l *LRU[K, V, M]) DeleteWhere(pred func(M) bool) int {
	removed := 0
	for el := l.order.Front(); el != nil; {
		next := el.Next()
		if pred(el.Value.(*Entry[K, V, M]).Meta) {
			l.remove(el)
			removed++
		}
		el = next
	}
	return removed
}

// Clear removes every entry.
func (l *LRU[K, V, M]) Clear() {
	l.order.Init()
	l.items = make(map[K]*list.Element)
	l.total = 0
}

// Entries returns a snapshot, oldest first.
func (l *LRU[K, V, M]) Entries() []Entry[K, V, M] {
	out := make([]Entry[K, V, M], 0, l.order.Len())
	for el := l.order.Front(); el != nil; el = el.Next() {
		out = append(out, *el.Value.(*Entry[K, V, M]))
	}
	return out
}

func (l *LRU[K, V, M]) remove(el *list.Element) {
	e := el.Value.(*Entry[K, V, M])
	l.order.Remove(el)
	delete(l.items, e.Key)
	l.total -= e.Bytes
}

func (l *LRU[K, V, M]) evict() {
	keep := 0
	if l.o.KeepNewest {
		keep = 1
	}
	for l.total > l.o.Budget && l.order.Len() > keep {
		l.remove(l.order.Front())
	}
}
