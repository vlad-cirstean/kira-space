// Package enginecache holds L2 pages and L3 counts; L1 metadata lives in storage so the tree
// renders offline.
package enginecache

import (
	"container/list"
	"strconv"
	"time"
)

// EntryMeta is the per-entry metadata DeleteWhere matches on.
type EntryMeta struct {
	ConnectionID string
	Path         string
	Label        string
}

type lruEntry[V any] struct {
	key   string
	value V
	bytes int
	at    time.Time
	meta  EntryMeta
}

// LruEntry is one row of a ByteLru snapshot, returned by Entries().
type LruEntry[V any] struct {
	Key   string
	Value V
	Bytes int
	At    time.Time
	Meta  EntryMeta
}

// ByteLru is a byte-budgeted LRU (map plus container/list); unsynchronized, as Cache's mutex guards
// it.
type ByteLru[V any] struct {
	budget int
	total  int
	order  *list.List // front = oldest, back = newest
	items  map[string]*list.Element
	warn   func(msg string)
}

// NewByteLru constructs a ByteLru with budgetBytes and an optional half-budget-refusal logger.
func NewByteLru[V any](budgetBytes int, warn func(msg string)) *ByteLru[V] {
	if warn == nil {
		warn = func(string) {}
	}
	return &ByteLru[V]{budget: budgetBytes, order: list.New(), items: make(map[string]*list.Element), warn: warn}
}

func (l *ByteLru[V]) BudgetBytes() int { return l.budget }
func (l *ByteLru[V]) Bytes() int       { return l.total }
func (l *ByteLru[V]) Size() int        { return len(l.items) }

// SetBudget sets the byte budget; the next Set or Update evicts down to it.
func (l *ByteLru[V]) SetBudget(bytes int) {
	l.budget = bytes
	l.evictToBudget()
}

// Get returns the value for key; a hit moves the entry to the newest end.
func (l *ByteLru[V]) Get(key string) (V, bool) {
	el, ok := l.items[key]
	if !ok {
		var zero V
		return zero, false
	}
	l.order.MoveToBack(el)
	return el.Value.(*lruEntry[V]).value, true
}

// Set skips an entry over half the budget so one big page evicts nothing, then trims to budget.
func (l *ByteLru[V]) Set(key string, value V, bytes int, meta EntryMeta) {
	if bytes > l.budget/2 {
		l.warn(warnMessage(meta.Label, bytes, l.budget))
		return
	}
	if existing, ok := l.items[key]; ok {
		l.total -= existing.Value.(*lruEntry[V]).bytes
		l.order.Remove(existing)
		delete(l.items, key)
	}
	el := l.order.PushBack(&lruEntry[V]{key: key, value: value, bytes: bytes, at: time.Now(), meta: meta})
	l.items[key] = el
	l.total += bytes
	l.evictToBudget()
}

func warnMessage(label string, bytes, budget int) string {
	return "cache: refusing to store " + label + ": " + strconv.Itoa(bytes) + " bytes exceeds half the " +
		strconv.Itoa(budget) + "-byte budget"
}

// Update replaces an existing entry's value and size in place, keeping its `at` and eviction
// position.
func (l *ByteLru[V]) Update(key string, value V, bytes int) bool {
	el, ok := l.items[key]
	if !ok {
		return false
	}
	entry := el.Value.(*lruEntry[V])
	l.total += bytes - entry.bytes
	entry.value = value
	entry.bytes = bytes
	l.evictToBudget()
	return true
}

// Delete removes key and reports whether it existed.
func (l *ByteLru[V]) Delete(key string) bool {
	el, ok := l.items[key]
	if !ok {
		return false
	}
	l.order.Remove(el)
	delete(l.items, key)
	l.total -= el.Value.(*lruEntry[V]).bytes
	return true
}

// DeleteWhere removes every entry whose meta satisfies pred and returns the count.
func (l *ByteLru[V]) DeleteWhere(pred func(EntryMeta) bool) int {
	removed := 0
	for el := l.order.Front(); el != nil; {
		next := el.Next()
		entry := el.Value.(*lruEntry[V])
		if pred(entry.meta) {
			l.order.Remove(el)
			delete(l.items, entry.key)
			l.total -= entry.bytes
			removed++
		}
		el = next
	}
	return removed
}

// Clear removes every entry.
func (l *ByteLru[V]) Clear() {
	l.order.Init()
	l.items = make(map[string]*list.Element)
	l.total = 0
}

// Entries returns a snapshot, oldest first.
func (l *ByteLru[V]) Entries() []LruEntry[V] {
	out := make([]LruEntry[V], 0, l.order.Len())
	for el := l.order.Front(); el != nil; el = el.Next() {
		e := el.Value.(*lruEntry[V])
		out = append(out, LruEntry[V]{Key: e.key, Value: e.value, Bytes: e.bytes, At: e.at, Meta: e.meta})
	}
	return out
}

func (l *ByteLru[V]) evictToBudget() {
	for l.total > l.budget {
		front := l.order.Front()
		if front == nil {
			break
		}
		entry := front.Value.(*lruEntry[V])
		l.order.Remove(front)
		delete(l.items, entry.key)
		l.total -= entry.bytes
	}
}
